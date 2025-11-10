import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/tauri";
import { AppConfig } from "../types/config";
import { Input } from "./ui/input";
import { Label } from "./ui/label";
import { Switch } from "./ui/switch";

export function Settings() {
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    loadSettings();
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
      alert("設定を保存しました");
    } catch (err) {
      console.error("Failed to save settings:", err);
      setError(err instanceof Error ? err.message : String(err));
      alert(`設定の保存に失敗しました: ${err}`);
    } finally {
      setSaving(false);
    }
  };

  const resetSettings = async () => {
    if (!confirm("設定をデフォルトに戻しますか？")) return;

    try {
      setSaving(true);
      setError(null);
      const result = await invoke<AppConfig>("reset_settings");
      setConfig(result);
      alert("設定をリセットしました");
    } catch (err) {
      console.error("Failed to reset settings:", err);
      setError(err instanceof Error ? err.message : String(err));
      alert(`設定のリセットに失敗しました: ${err}`);
    } finally {
      setSaving(false);
    }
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
      <div className="flex items-center justify-center h-64">
        <div className="text-lg text-destructive">
          エラー: {error || "設定を読み込めませんでした"}
        </div>
      </div>
    );
  }

  return (
    <div className="max-w-4xl mx-auto p-6 space-y-8">
      <div className="flex items-center justify-between">
        <h1 className="text-3xl font-bold">設定</h1>
        <div className="space-x-2">
          <button
            onClick={resetSettings}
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
          <p className="text-sm text-muted-foreground">
            VRChatのスクリーンショットが保存されるフォルダ
          </p>
        </div>

        <div className="space-y-2">
          <Label htmlFor="vrchat-log">VRChat ログフォルダ</Label>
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
          <p className="text-sm text-muted-foreground">
            VRChatのログファイルが保存されるフォルダ
          </p>
        </div>

        <div className="space-y-2">
          <Label htmlFor="database">データベースパス</Label>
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
  );
}
