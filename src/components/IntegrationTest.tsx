import { useState } from "react";
import { invoke } from "@tauri-apps/api/tauri";

interface TestResult {
  name: string;
  status: "pending" | "success" | "error";
  message?: string;
  data?: any;
}

export function IntegrationTest() {
  const [results, setResults] = useState<TestResult[]>([]);
  const [running, setRunning] = useState(false);

  const updateResult = (name: string, status: TestResult["status"], message?: string, data?: any) => {
    setResults((prev) => {
      const existing = prev.find((r) => r.name === name);
      if (existing) {
        return prev.map((r) =>
          r.name === name ? { ...r, status, message, data } : r
        );
      }
      return [...prev, { name, status, message, data }];
    });
  };

  const runTests = async () => {
    setRunning(true);
    setResults([]);

    // Test 1: greet command
    try {
      updateResult("greet", "pending");
      const response = await invoke<string>("greet", { name: "Test" });
      updateResult("greet", "success", `Response: ${response}`, { response });
    } catch (error) {
      updateResult("greet", "error", `Error: ${error}`);
    }

    // Test 2: get_settings
    try {
      updateResult("get_settings", "pending");
      const settings = await invoke("get_settings");
      updateResult("get_settings", "success", "Settings retrieved", settings);
    } catch (error) {
      updateResult("get_settings", "error", `Error: ${error}`);
    }

    // Test 3: get_monitoring_status
    try {
      updateResult("get_monitoring_status", "pending");
      const status = await invoke("get_monitoring_status");
      updateResult("get_monitoring_status", "success", "Status retrieved", status);
    } catch (error) {
      updateResult("get_monitoring_status", "error", `Error: ${error}`);
    }

    // Test 4: get_tags
    try {
      updateResult("get_tags", "pending");
      const tags = await invoke("get_tags");
      updateResult("get_tags", "success", `Found ${Array.isArray(tags) ? tags.length : 0} tags`, tags);
    } catch (error) {
      updateResult("get_tags", "error", `Error: ${error}`);
    }

    // Test 5: get_photos
    try {
      updateResult("get_photos", "pending");
      const photos = await invoke("get_photos", { limit: 10 });
      updateResult("get_photos", "success", `Found ${Array.isArray(photos) ? photos.length : 0} photos`, photos);
    } catch (error) {
      updateResult("get_photos", "error", `Error: ${error}`);
    }

    // Test 6: get_camera_snapshot
    try {
      updateResult("get_camera_snapshot", "pending");
      const snapshot = await invoke("get_camera_snapshot");
      updateResult("get_camera_snapshot", "success", "Snapshot retrieved", snapshot);
    } catch (error) {
      updateResult("get_camera_snapshot", "error", `Error: ${error}`);
    }

    setRunning(false);
  };

  return (
    <div className="min-h-screen bg-gray-50 dark:bg-gray-900 p-8">
      <div className="max-w-4xl mx-auto">
        <div className="bg-white dark:bg-gray-800 rounded-lg shadow-lg p-8">
          <h1 className="text-3xl font-bold text-gray-900 dark:text-white mb-6">
            Integration Tests
          </h1>

          <button
            onClick={runTests}
            disabled={running}
            className="px-6 py-3 bg-indigo-600 hover:bg-indigo-700 disabled:bg-gray-400 text-white font-semibold rounded-lg shadow-md transition duration-200 mb-6"
          >
            {running ? "Running..." : "Run All Tests"}
          </button>

          <div className="space-y-4">
            {results.map((result) => (
              <div
                key={result.name}
                className={`p-4 rounded-lg border-2 ${result.status === "success"
                    ? "bg-green-50 dark:bg-green-900/20 border-green-500"
                    : result.status === "error"
                      ? "bg-red-50 dark:bg-red-900/20 border-red-500"
                      : "bg-gray-50 dark:bg-gray-800 border-gray-300"
                  }`}
              >
                <div className="flex items-center justify-between mb-2">
                  <h3 className="font-semibold text-lg text-gray-900 dark:text-white">
                    {result.name}
                  </h3>
                  <span
                    className={`px-3 py-1 rounded-full text-sm font-medium ${result.status === "success"
                        ? "bg-green-100 text-green-800 dark:bg-green-800 dark:text-green-100"
                        : result.status === "error"
                          ? "bg-red-100 text-red-800 dark:bg-red-800 dark:text-red-100"
                          : "bg-gray-100 text-gray-800 dark:bg-gray-700 dark:text-gray-100"
                      }`}
                  >
                    {result.status}
                  </span>
                </div>
                {result.message && (
                  <p className="text-sm text-gray-600 dark:text-gray-300 mb-2">
                    {result.message}
                  </p>
                )}
                {result.data && (
                  <details className="mt-2">
                    <summary className="cursor-pointer text-sm text-gray-500 dark:text-gray-400 hover:text-gray-700 dark:hover:text-gray-200">
                      Show data
                    </summary>
                    <pre className="mt-2 p-3 bg-gray-100 dark:bg-gray-700 rounded text-xs overflow-auto">
                      {JSON.stringify(result.data, null, 2)}
                    </pre>
                  </details>
                )}
              </div>
            ))}
          </div>

          {results.length > 0 && (
            <div className="mt-6 p-4 bg-blue-50 dark:bg-blue-900/20 border-2 border-blue-500 rounded-lg">
              <h3 className="font-semibold text-lg text-gray-900 dark:text-white mb-2">
                Summary
              </h3>
              <p className="text-gray-700 dark:text-gray-300">
                Total: {results.length} |
                Success: {results.filter((r) => r.status === "success").length} |
                Error: {results.filter((r) => r.status === "error").length} |
                Pending: {results.filter((r) => r.status === "pending").length}
              </p>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
