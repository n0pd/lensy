import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/tauri";
import { open } from "@tauri-apps/api/dialog";
import { listen } from "@tauri-apps/api/event";
import { toast } from "sonner";
import { FolderOpen, ScanSearch, Trash2, Wrench } from "lucide-react";
import { AppConfig } from "../types/config";
import { ScanResult, ScanProgress, CleanupResult, RepairResult } from "../types/photo";
import { Input } from "./ui/input";
import { Label } from "./ui/label";
import { Switch } from "./ui/switch";
import { Button } from "./ui/button";
import { Progress } from "./ui/progress";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "./ui/alert-dialog";

/**
 * Settings panel component for app configuration and maintenance.
 * 
 * Features:
 * - VRChat paths configuration
 * - OSC settings
 * - Thumbnail quality settings
 * - UI preferences
 * - Monitoring options
 * - Performance settings
 * - Maintenance operations (scan, cleanup, repair)
 */
export function Settings() {
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [showResetDialog, setShowResetDialog] = useState(false);

  // Scan progress state
  const [isScanning, setIsScanning] = useState(false);
  const [scanProgress, setScanProgress] = useState<ScanProgress | null>(null);
  const [isCleaning, setIsCleaning] = useState(false);
  const [isRepairing, setIsRepairing] = useState(false);

  useEffect(() => {
    loadSettings();

    // Listen for scan progress events
    const unlistenPromise = listen<ScanProgress>('scan-progress', (event) => {
      setScanProgress(event.payload);

      if (event.payload.phase === 'complete') {
        setIsScanning(false);
        toast.success(event.payload.message);
      }
    });

    return () => {
      unlistenPromise.then(fn => fn());
    };
  }, []);

  const loadSettings = async () => {
    try {
      setLoading(true);
      setError(null);
      const result = await invoke<AppConfig>("get_settings");
      setConfig(result);
    } catch (err) {
      console.error("Failed to load settings:", err);
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  };

  const saveSettings = async () => {
    if (!config) return;

    try {
      setSaving(true);
      setError(null);
      await invoke("update_settings", { config });
      toast.success("設定を保存しました");
    } catch (err) {
      console.error("Failed to save settings:", err);
      setError(err instanceof Error ? err.message : String(err));
      toast.error(`設定の保存に失敗しました: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setSaving(false);
    }
  };

  const resetSettings = async () => {
    try {
      setSaving(true);
      setError(null);
      const result = await invoke<AppConfig>("reset_settings");
      setConfig(result);
      setShowResetDialog(false);
      toast.success("設定をリセットしました");
    } catch (err) {
      console.error("Failed to reset settings:", err);
      setError(err instanceof Error ? err.message : String(err));
      toast.error(`設定のリセットに失敗しました: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setSaving(false);
    }
  };

  const selectFolder = async (pathType: 'vrchat_photos' | 'vrchat_log' | 'database') => {
    try {
      const selected = await open({
        directory: pathType !== 'database',
        multiple: false,
        title: pathType === 'vrchat_photos' ? 'VRChat写真フォルダを選択' :
          pathType === 'vrchat_log' ? 'VRChatログフォルダを選択' :
            'データベースファイルを選択',
      });

      if (selected && typeof selected === 'string') {
        setConfig({
          ...config!,
          paths: { ...config!.paths, [pathType]: selected },
        });
      }
    } catch (err) {
      console.error("Failed to select folder:", err);
      toast.error("フォルダの選択に失敗しました");
    }
  };

  /**
   * Initiates a scan of the VRChat photos directory for undetected photos.
   * 
   * Scans dated folders (YYYY-MM format) and ingests photos not yet in the database.
   * Progress updates are received via 'scan-progress' events.
   */
  const handleScanPhotos = async () => {
    setIsScanning(true);
    setScanProgress(null);

    try {
      const result = await invoke<ScanResult>('scan_undetected_photos');
      console.log('Scan completed:', result);
    } catch (err) {
      console.error('Scan failed:', err);
      toast.error(`スキャン失敗: ${err instanceof Error ? err.message : String(err)}`);
      setIsScanning(false);
    }
  };

  /**
   * Removes database records for photos whose files no longer exist on disk.
   * 
   * This cleanup operation scans all photo records and deletes entries
   * where the source file has been moved or deleted.
   */
  const handleCleanupMissing = async () => {
    setIsCleaning(true);

    try {
      const result = await invoke<CleanupResult>('cleanup_missing_photos');
      console.log('Cleanup completed:', result);
      toast.success(`${result.removed_count}件の欠損写真レコードを削除しました`);
    } catch (err) {
      console.error('Cleanup failed:', err);
      toast.error(`クリーンアップ失敗: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setIsCleaning(false);
    }
  };

  /**
   * Verifies integrity of all thumbnails and repairs missing or corrupted ones.
   * 
   * Checks both preview (64x64) and standard (200x200) thumbnails for:
   * - Missing files
   * - Corrupted image files
   * 
   * Regenerates any problematic thumbnails and displays detailed statistics.
   */
  const handleRepairThumbnails = async () => {
    setIsRepairing(true);

    try {
      toast.info('サムネイルの検証と修復を開始します...');
      const result = await invoke<RepairResult>('verify_and_repair_thumbnails');
      console.log('Repair completed:', result);

      const message = `
プレビュー: ${result.repaired_preview}/${result.missing_preview + result.corrupted_preview}件修復
サムネイル: ${result.repaired_thumbnail}/${result.missing_thumbnail + result.corrupted_thumbnail}件修復
      `.trim();

      toast.success(message);
    } catch (err) {
      console.error('Repair failed:', err);
      toast.error(`修復失敗: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setIsRepairing(false);
    }
  };

  const getPhaseLabel = (phase: string) => {
    switch (phase) {
      case 'scanning': return 'フォルダをスキャン中...';
      case 'ingesting': return '写真を登録中...';
      case 'thumbnails': return 'サムネイルを生成中...';
      case 'complete': return '完了！';
      default: return '';
    }
  };

  const getScanProgressPercentage = () => {
    if (!scanProgress || scanProgress.total === 0) return 0;
    return Math.round((scanProgress.current / scanProgress.total) * 100);
  };

  if (loading) {
    return (
      <div className="flex items-center justify-center h-64">
        <div className="text-lg text-muted-foreground">読み込み中...</div>
      </div>
    );
  }

  if (error || !config) {
    return (
      <div className="flex flex-col items-center justify-center h-64 gap-4">
        <div className="text-center space-y-2">
          <div className="text-lg font-semibold text-destructive">設定の読み込みに失敗しました</div>
          <div className="text-sm text-muted-foreground max-w-md">
            {error || "設定ファイルが見つかりません"}
          </div>
          <div className="text-sm text-muted-foreground">
            以下を確認してください：
          </div>
          <ul className="text-sm text-muted-foreground text-left list-disc list-inside">
            <li>設定ファイルが破損していないか</li>
            <li>アプリケーションに必要な権限があるか</li>
            <li>データベースファイルにアクセスできるか</li>
          </ul>
        </div>
        <Button onClick={loadSettings} variant="outline">
          再試行
        </Button>
      </div>
    );
  }

  return (
    <>
      <div className="max-w-4xl mx-auto p-6 space-y-8">
        <div className="flex items-center justify-between">
          <h1 className="text-3xl font-bold">設定</h1>
          <div className="space-x-2">
            <button
              onClick={() => setShowResetDialog(true)}
              disabled={saving}
              className="px-4 py-2 bg-secondary hover:bg-secondary/80 rounded-lg disabled:opacity-50"
            >
              リセット
            </button>
            <button
              onClick={saveSettings}
              disabled={saving}
              className="px-4 py-2 bg-primary hover:bg-primary/90 text-primary-foreground rounded-lg disabled:opacity-50"
            >
              {saving ? "保存中..." : "保存"}
            </button>
          </div>
        </div>

        {/* パス設定 */}
        <section className="space-y-4">
          <h2 className="text-2xl font-semibold border-b pb-2">パス設定</h2>

          <div className="space-y-2">
            <Label htmlFor="vrchat-photos">VRChat 写真フォルダ</Label>
            <div className="flex gap-2">
              <Input
                id="vrchat-photos"
                value={config.paths.vrchat_photos}
                onChange={(e) =>
                  setConfig({
                    ...config,
                    paths: { ...config.paths, vrchat_photos: e.target.value },
                  })
                }
                placeholder="%USERPROFILE%/Pictures/VRChat"
              />
              <Button
                type="button"
                variant="outline"
                size="icon"
                onClick={() => selectFolder('vrchat_photos')}
                title="フォルダを選択"
              >
                <FolderOpen className="h-4 w-4" />
              </Button>
            </div>
            <p className="text-sm text-muted-foreground">
              VRChatのスクリーンショットが保存されるフォルダ
            </p>
          </div>

          <div className="space-y-2">
            <Label htmlFor="vrchat-log">VRChat ログフォルダ</Label>
            <div className="flex gap-2">
              <Input
                id="vrchat-log"
                value={config.paths.vrchat_log}
                onChange={(e) =>
                  setConfig({
                    ...config,
                    paths: { ...config.paths, vrchat_log: e.target.value },
                  })
                }
                placeholder="%LOCALAPPDATA%Low/VRChat/VRChat"
              />
              <Button
                type="button"
                variant="outline"
                size="icon"
                onClick={() => selectFolder('vrchat_log')}
                title="フォルダを選択"
              >
                <FolderOpen className="h-4 w-4" />
              </Button>
            </div>
            <p className="text-sm text-muted-foreground">
              VRChatのログファイルが保存されるフォルダ
            </p>
          </div>

          <div className="space-y-2">
            <Label htmlFor="database">データベースパス</Label>
            <div className="flex gap-2">
              <Input
                id="database"
                value={config.paths.database}
                onChange={(e) =>
                  setConfig({
                    ...config,
                    paths: { ...config.paths, database: e.target.value },
                  })
                }
                placeholder="%LOCALAPPDATA%/lensy/photos.db"
              />
              <Button
                type="button"
                variant="outline"
                size="icon"
                onClick={() => selectFolder('database')}
                title="ファイルを選択"
              >
                <FolderOpen className="h-4 w-4" />
              </Button>
            </div>
            <p className="text-sm text-muted-foreground">
              写真データベースの保存先
            </p>
          </div>
        </section>

        {/* OSC設定 */}
        <section className="space-y-4">
          <h2 className="text-2xl font-semibold border-b pb-2">OSC設定</h2>

          <div className="flex items-center justify-between">
            <div className="space-y-1">
              <Label htmlFor="osc-enabled">OSC有効化</Label>
              <p className="text-sm text-muted-foreground">
                VirtualLens2からカメラパラメータを受信
              </p>
            </div>
            <Switch
              id="osc-enabled"
              checked={config.osc.enabled}
              onCheckedChange={(checked) =>
                setConfig({
                  ...config,
                  osc: { ...config.osc, enabled: checked },
                })
              }
            />
          </div>

          <div className="grid grid-cols-2 gap-4">
            <div className="space-y-2">
              <Label htmlFor="osc-address">アドレス</Label>
              <Input
                id="osc-address"
                value={config.osc.address}
                onChange={(e) =>
                  setConfig({
                    ...config,
                    osc: { ...config.osc, address: e.target.value },
                  })
                }
                placeholder="127.0.0.1"
              />
            </div>

            <div className="space-y-2">
              <Label htmlFor="osc-port">ポート</Label>
              <Input
                id="osc-port"
                type="number"
                value={config.osc.port}
                onChange={(e) =>
                  setConfig({
                    ...config,
                    osc: { ...config.osc, port: parseInt(e.target.value) || 9001 },
                  })
                }
                placeholder="9001"
              />
            </div>
          </div>
        </section>

        {/* サムネイル設定 */}
        <section className="space-y-4">
          <h2 className="text-2xl font-semibold border-b pb-2">サムネイル設定</h2>

          <div className="flex items-center justify-between">
            <div className="space-y-1">
              <Label htmlFor="thumbnail-cache">キャッシュ有効化</Label>
              <p className="text-sm text-muted-foreground">
                サムネイルをキャッシュして高速表示
              </p>
            </div>
            <Switch
              id="thumbnail-cache"
              checked={config.thumbnail.cache_enabled}
              onCheckedChange={(checked) =>
                setConfig({
                  ...config,
                  thumbnail: { ...config.thumbnail, cache_enabled: checked },
                })
              }
            />
          </div>

          <div className="grid grid-cols-2 gap-4">
            <div className="space-y-2">
              <Label htmlFor="thumbnail-quality">品質 (1-100)</Label>
              <Input
                id="thumbnail-quality"
                type="number"
                min="1"
                max="100"
                value={config.thumbnail.quality}
                onChange={(e) =>
                  setConfig({
                    ...config,
                    thumbnail: {
                      ...config.thumbnail,
                      quality: parseInt(e.target.value) || 85,
                    },
                  })
                }
                placeholder="85"
              />
            </div>

            <div className="space-y-2">
              <Label htmlFor="thumbnail-format">フォーマット</Label>
              <Input
                id="thumbnail-format"
                value={config.thumbnail.format}
                onChange={(e) =>
                  setConfig({
                    ...config,
                    thumbnail: { ...config.thumbnail, format: e.target.value },
                  })
                }
                placeholder="jpeg"
              />
            </div>
          </div>
        </section>

        {/* モニタリング設定 */}
        <section className="space-y-4">
          <h2 className="text-2xl font-semibold border-b pb-2">モニタリング設定</h2>

          <div className="flex items-center justify-between">
            <div className="space-y-1">
              <Label htmlFor="auto-start">自動開始</Label>
              <p className="text-sm text-muted-foreground">
                アプリ起動時に自動でモニタリング開始
              </p>
            </div>
            <Switch
              id="auto-start"
              checked={config.monitoring.auto_start}
              onCheckedChange={(checked) =>
                setConfig({
                  ...config,
                  monitoring: { ...config.monitoring, auto_start: checked },
                })
              }
            />
          </div>

          <div className="flex items-center justify-between">
            <div className="space-y-1">
              <Label htmlFor="scan-startup">起動時スキャン</Label>
              <p className="text-sm text-muted-foreground">
                起動時に既存のログをスキャン
              </p>
            </div>
            <Switch
              id="scan-startup"
              checked={config.monitoring.scan_on_startup}
              onCheckedChange={(checked) =>
                setConfig({
                  ...config,
                  monitoring: { ...config.monitoring, scan_on_startup: checked },
                })
              }
            />
          </div>

          <div className="flex items-center justify-between">
            <div className="space-y-1">
              <Label htmlFor="watch-log">ログファイル監視</Label>
              <p className="text-sm text-muted-foreground">
                ログファイルの変更をリアルタイムで監視
              </p>
            </div>
            <Switch
              id="watch-log"
              checked={config.monitoring.watch_log_file}
              onCheckedChange={(checked) =>
                setConfig({
                  ...config,
                  monitoring: { ...config.monitoring, watch_log_file: checked },
                })
              }
            />
          </div>
        </section>

        {/* 写真スキャン */}
        <section className="space-y-4">
          <h2 className="text-2xl font-semibold border-b pb-2">写真スキャン</h2>

          <div className="space-y-4">
            <div className="space-y-2">
              <p className="text-sm text-muted-foreground">
                VRChat写真フォルダ内の未登録写真をスキャンしてデータベースに追加します。
              </p>
              <div className="flex gap-2">
                <Button
                  onClick={handleScanPhotos}
                  disabled={isScanning || isCleaning || isRepairing}
                  className="flex-1 sm:flex-none"
                >
                  <ScanSearch className="mr-2 h-4 w-4" />
                  {isScanning ? 'スキャン中...' : '未検出の写真をスキャン'}
                </Button>

                <Button
                  onClick={handleCleanupMissing}
                  disabled={isScanning || isCleaning || isRepairing}
                  variant="outline"
                  className="flex-1 sm:flex-none"
                >
                  <Trash2 className="mr-2 h-4 w-4" />
                  {isCleaning ? 'クリーンアップ中...' : '欠損ファイルをクリーンアップ'}
                </Button>

                <Button
                  onClick={handleRepairThumbnails}
                  disabled={isScanning || isCleaning || isRepairing}
                  variant="outline"
                  className="flex-1 sm:flex-none"
                >
                  <Wrench className="mr-2 h-4 w-4" />
                  {isRepairing ? '修復中...' : 'サムネイルを検証・修復'}
                </Button>
              </div>
              <p className="text-xs text-muted-foreground">
                クリーンアップは削除された写真のレコードを削除、修復は破損・欠損したサムネイルを再生成します。
              </p>
            </div>

            {scanProgress && (
              <div className="space-y-3 p-4 bg-muted rounded-lg">
                <div className="flex justify-between text-sm">
                  <span className="font-medium">{getPhaseLabel(scanProgress.phase)}</span>
                  <span className="text-muted-foreground">
                    {scanProgress.current} / {scanProgress.total}
                  </span>
                </div>

                <Progress value={getScanProgressPercentage()} className="h-2" />

                <p className="text-sm text-muted-foreground">
                  {scanProgress.message}
                </p>
              </div>
            )}
          </div>
        </section>

        {/* パフォーマンス設定 */}
        <section className="space-y-4">
          <h2 className="text-2xl font-semibold border-b pb-2">パフォーマンス設定</h2>

          <div className="grid grid-cols-2 gap-4">
            <div className="space-y-2">
              <Label htmlFor="cache-size">最大キャッシュサイズ (MB)</Label>
              <Input
                id="cache-size"
                type="number"
                min="100"
                max="10000"
                value={config.performance.max_thumbnail_cache_mb}
                onChange={(e) =>
                  setConfig({
                    ...config,
                    performance: {
                      ...config.performance,
                      max_thumbnail_cache_mb: parseInt(e.target.value) || 500,
                    },
                  })
                }
                placeholder="500"
              />
            </div>

            <div className="space-y-2">
              <Label htmlFor="concurrent-gen">同時生成数</Label>
              <Input
                id="concurrent-gen"
                type="number"
                min="1"
                max="16"
                value={config.performance.concurrent_thumbnail_generation}
                onChange={(e) =>
                  setConfig({
                    ...config,
                    performance: {
                      ...config.performance,
                      concurrent_thumbnail_generation: parseInt(e.target.value) || 4,
                    },
                  })
                }
                placeholder="4"
              />
              <p className="text-sm text-muted-foreground">
                サムネイルを同時に生成する数
              </p>
            </div>
          </div>
        </section>
      </div>

      <AlertDialog open={showResetDialog} onOpenChange={setShowResetDialog}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>設定をリセット</AlertDialogTitle>
            <AlertDialogDescription>
              すべての設定をデフォルト値に戻します。この操作は取り消せません。
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>キャンセル</AlertDialogCancel>
            <AlertDialogAction onClick={resetSettings}>
              リセット
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}
