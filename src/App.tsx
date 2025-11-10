import { useState } from "react";
import { invoke } from "@tauri-apps/api/tauri";
import { IntegrationTest } from "./components/IntegrationTest";
import { PhotoGrid } from "./components/PhotoGrid";
import { Settings } from "./components/Settings";

function App() {
  const [currentView, setCurrentView] = useState<"home" | "photos" | "settings" | "tests">("home");
  const [greeting, setGreeting] = useState("");

  async function greet() {
    // Learn more about Tauri commands at https://tauri.app/v1/guides/features/command
    try {
      const response = await invoke<string>("greet", { name: "Lensy" });
      setGreeting(response);
    } catch (error) {
      console.error("Error calling greet command:", error);
      setGreeting("Tauri backend is ready!");
    }
  }

  if (currentView === "tests") {
    return <IntegrationTest />;
  }

  if (currentView === "settings") {
    return (
      <div className="min-h-screen bg-background">
        <header className="border-b">
          <div className="container mx-auto px-4 py-4 flex items-center justify-between">
            <h1 className="text-2xl font-bold">Lensy - Settings</h1>
            <button
              onClick={() => setCurrentView("home")}
              className="px-4 py-2 bg-secondary hover:bg-secondary/80 rounded-lg transition"
            >
              ← Back to Home
            </button>
          </div>
        </header>
        <main>
          <Settings />
        </main>
      </div>
    );
  }

  if (currentView === "photos") {
    return (
      <div className="min-h-screen bg-background">
        <header className="border-b">
          <div className="container mx-auto px-4 py-4 flex items-center justify-between">
            <h1 className="text-2xl font-bold">Lensy - Photo Gallery</h1>
            <button
              onClick={() => setCurrentView("home")}
              className="px-4 py-2 bg-secondary hover:bg-secondary/80 rounded-lg transition"
            >
              ← Back to Home
            </button>
          </div>
        </header>
        <main>
          <PhotoGrid />
        </main>
      </div>
    );
  }

  return (
    <div className="min-h-screen bg-gradient-to-br from-blue-50 to-indigo-100 dark:from-gray-900 dark:to-gray-800">
      <div className="container mx-auto px-4 py-16">
        <div className="max-w-2xl mx-auto text-center">
          <h1 className="text-6xl font-bold text-gray-900 dark:text-white mb-4">
            Welcome to Lensy
          </h1>
          <p className="text-xl text-gray-600 dark:text-gray-300 mb-8">
            VRChat Photo Manager with VirtualLens2 Support
          </p>

          <div className="bg-white dark:bg-gray-800 rounded-lg shadow-xl p-8 mb-8">
            <h2 className="text-2xl font-semibold text-gray-800 dark:text-white mb-4">
              Hello, World! 🎉
            </h2>
            <p className="text-gray-600 dark:text-gray-300 mb-6">
              This is a minimal Tauri + React + TypeScript + Bun setup
            </p>

            <div className="flex gap-4 justify-center mb-6">
              <button
                onClick={greet}
                className="px-6 py-3 bg-indigo-600 hover:bg-indigo-700 text-white font-semibold rounded-lg shadow-md transition duration-200 ease-in-out transform hover:scale-105"
              >
                Test Tauri Backend
              </button>

              <button
                onClick={() => setCurrentView("photos")}
                className="px-6 py-3 bg-blue-600 hover:bg-blue-700 text-white font-semibold rounded-lg shadow-md transition duration-200 ease-in-out transform hover:scale-105"
              >
                View Photos
              </button>

              <button
                onClick={() => setCurrentView("settings")}
                className="px-6 py-3 bg-purple-600 hover:bg-purple-700 text-white font-semibold rounded-lg shadow-md transition duration-200 ease-in-out transform hover:scale-105"
              >
                Settings
              </button>

              <button
                onClick={() => setCurrentView("tests")}
                className="px-6 py-3 bg-green-600 hover:bg-green-700 text-white font-semibold rounded-lg shadow-md transition duration-200 ease-in-out transform hover:scale-105"
              >
                Run Integration Tests
              </button>
            </div>

            {greeting && (
              <div className="mt-6 p-4 bg-green-50 dark:bg-green-900/20 border border-green-200 dark:border-green-800 rounded-lg">
                <p className="text-green-800 dark:text-green-200 font-medium">
                  {greeting}
                </p>
              </div>
            )}
          </div>

          <div className="grid grid-cols-1 md:grid-cols-3 gap-6">
            <div className="bg-white dark:bg-gray-800 rounded-lg shadow p-6">
              <h3 className="text-lg font-semibold text-gray-800 dark:text-white mb-2">
                ⚡ Fast
              </h3>
              <p className="text-gray-600 dark:text-gray-300 text-sm">
                Built with Bun for ultra-fast development
              </p>
            </div>

            <div className="bg-white dark:bg-gray-800 rounded-lg shadow p-6">
              <h3 className="text-lg font-semibold text-gray-800 dark:text-white mb-2">
                🎨 Modern
              </h3>
              <p className="text-gray-600 dark:text-gray-300 text-sm">
                Tailwind CSS & shadcn/ui components
              </p>
            </div>

            <div className="bg-white dark:bg-gray-800 rounded-lg shadow p-6">
              <h3 className="text-lg font-semibold text-gray-800 dark:text-white mb-2">
                🦀 Powerful
              </h3>
              <p className="text-gray-600 dark:text-gray-300 text-sm">
                Rust backend with Tauri framework
              </p>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}

export default App;
