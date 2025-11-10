import { useState, useEffect } from "react";
import { Settings as SettingsIcon, Image, TestTube } from "lucide-react";
import { IntegrationTest } from "./components/IntegrationTest";
import { PhotoGrid } from "./components/PhotoGrid";
import { Settings } from "./components/Settings";
import { ModeToggle } from "./components/ModeToggle";
import { Button } from "./components/ui/button";
import { Toaster } from "./components/ui/sonner";

const isDev = import.meta.env.DEV;

function App() {
  const [currentView, setCurrentView] = useState<"photos" | "settings" | "tests">("photos");

  // キーボードショートカット
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      // Ctrl/Cmd + , で設定画面を開く
      if ((e.ctrlKey || e.metaKey) && e.key === ',') {
        e.preventDefault();
        setCurrentView("settings");
      }
      // Ctrl/Cmd + 1 で写真画面を開く
      if ((e.ctrlKey || e.metaKey) && e.key === '1') {
        e.preventDefault();
        setCurrentView("photos");
      }
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, []);

  // Empty Stateからの設定画面遷移
  useEffect(() => {
    const handleNavigateToSettings = () => {
      setCurrentView("settings");
    };

    window.addEventListener('navigate-to-settings', handleNavigateToSettings);
    return () => window.removeEventListener('navigate-to-settings', handleNavigateToSettings);
  }, []);

  // デバッグモード時のみテストビューを表示
  if (currentView === "tests" && isDev) {
    return <IntegrationTest />;
  }

  return (
    <div className="min-h-screen bg-background">
      {/* ヘッダー */}
      <header className="border-b sticky top-0 bg-background/95 backdrop-blur supports-[backdrop-filter]:bg-background/60 z-50">
        <div className="container mx-auto px-4 py-3 flex items-center justify-between">
          <div className="flex items-center gap-6">
            <h1 className="text-2xl font-bold">Lensy</h1>

            {/* ナビゲーション */}
            <nav className="flex items-center gap-2">
              <Button
                variant={currentView === "photos" ? "default" : "ghost"}
                size="sm"
                onClick={() => setCurrentView("photos")}
                className="gap-2"
              >
                <Image className="h-4 w-4" />
                Photos
              </Button>

              <Button
                variant={currentView === "settings" ? "default" : "ghost"}
                size="sm"
                onClick={() => setCurrentView("settings")}
                className="gap-2"
              >
                <SettingsIcon className="h-4 w-4" />
                Settings
              </Button>

              {isDev && (
                <Button
                  variant={currentView === "tests" ? "default" : "ghost"}
                  size="sm"
                  onClick={() => setCurrentView("tests")}
                  className="gap-2"
                >
                  <TestTube className="h-4 w-4" />
                  Tests
                </Button>
              )}
            </nav>
          </div>

          <div className="flex items-center gap-2">
            <ModeToggle />
          </div>
        </div>
      </header>

      {/* メインコンテンツ */}
      <main>
        {currentView === "photos" && <PhotoGrid />}
        {currentView === "settings" && <Settings />}
      </main>

      <Toaster />
    </div>
  );
}

export default App;
