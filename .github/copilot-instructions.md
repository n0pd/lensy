# Lensy - AI Coding Agent Instructions

## Project Overview
Lensy is a **Tauri desktop app** for managing VRChat photos. It combines a **Rust backend** with a **React/TypeScript frontend**, using Bun as the package manager. The app monitors VRChat logs, captures camera parameters via OSC (UDP), and manages photos in SQLite with automatic thumbnail generation.

## Architecture: Key Components

### Rust Backend (`src-tauri/src/`)
- **`state.rs`**: Central `AppState` manages lifecycle of background services (OSC listener, log monitor, photo ingest task)
- **`commands.rs`**: Tauri IPC commands exposed to frontend (all use `#[tauri::command]`)
- **`osc/listener.rs`**: UDP server (port 9001) capturing VirtualLens2 camera parameters in real-time
- **`log_monitor/watcher.rs`**: File watcher scanning VRChat logs for screenshot events using `notify` crate
- **`ingest.rs`**: Correlates log events with OSC snapshots, generates thumbnails, inserts to DB
- **`database/`**: SQLite schema (`schema.rs`), queries (`queries.rs`), connection management
- **`thumbnail.rs`**: Async image processing with `image` crate (400x400px thumbnails)

### React Frontend (`src/`)
- **`App.tsx`**: Main layout with keyboard shortcuts (Ctrl+, for settings, Ctrl+1 for photos)
- **`components/PhotoGrid.tsx`**: Primary view with date filtering, sorting, grid density controls
- **`components/Settings.tsx`**: Configuration UI for VRChat paths, OSC settings, thumbnail quality
- Uses **shadcn/ui** components (all in `components/ui/`) with Tailwind CSS
- IPC via `@tauri-apps/api` - use `invoke<T>("command_name", { args })` pattern

### Data Flow
1. VRChat screenshot → Log file updated → `LogMonitor` detects → Emits `LogEvent`
2. VirtualLens2 sends OSC → `OscListener` updates `CameraState` → Creates `CameraSnapshot`
3. `ingest_log_event()` correlates event + snapshot → Generates thumbnail → Inserts to `photos` table
4. Frontend polls `get_photos` command → Displays grid with thumbnails via `convertFileSrc()`

## Critical Development Workflows

### Running the App
```bash
bun run tauri:dev  # Starts Vite dev server (port 1420) + Rust backend
bun run tauri:build  # Production build
```

### Testing
- **Rust**: `cargo test` in `src-tauri/` (tests use `#[tokio::test]` for async)
- **Frontend**: Dev mode shows `IntegrationTest.tsx` component (Ctrl+T shortcut, only in DEV)
- Tests are co-located in modules using `#[cfg(test)]` blocks (see `log_monitor/parser.rs`, `osc/params.rs`)

### Database Migrations
- Schema defined in `database/schema.rs` as SQL constants (`CREATE_TABLE_PHOTOS`, etc.)
- Migrations run in `Database::initialize_schema()` - add new constants and call in sequence
- No migration framework - manual SQL execution via `rusqlite`

## Project-Specific Conventions

### Error Handling
- Backend: Use `anyhow::Result<T>` for internal logic, convert to `CommandResult<T>` at IPC boundary
- Frontend: Tauri commands throw errors as strings - catch and display via `toast.error()`
- Pattern: `context("descriptive message")` chains for better error traces

### Async Patterns
- **Tokio runtime**: All background services use `tokio::spawn()` for concurrent tasks
- **Channels**: `broadcast::channel` for OSC parameter updates, `oneshot::channel` for shutdown signals
- **Locking**: `parking_lot::Mutex/RwLock` (not `std::sync`) for better performance
- Frontend async: Use `async/await` with `invoke()` - never block the UI thread

### Type Safety Across IPC
- Rust structs must `#[derive(Serialize)]` for commands, `#[derive(Deserialize)]` for params
- Frontend TypeScript types in `src/types/` should mirror Rust DTOs (e.g., `PhotoSummary`)
- **Critical**: Keep `commands.rs` DTOs and `types/photo.ts` in sync manually

### UI Patterns
- **File paths**: Always use `convertFileSrc()` from `@tauri-apps/api/tauri` for displaying images
- **Keyboard shortcuts**: Register in `App.tsx` `useEffect` with window event listeners
- **Theme**: Uses `next-themes` - `ThemeProvider` wraps app, `ModeToggle` component switches modes
- **Toasts**: Import `toast` from `sonner` (not shadcn's toast component)

## Important Integration Points

### VRChat Integration
- **Photo path**: Default `%USERPROFILE%/Pictures/VRChat` (configurable)
- **Log path**: Default `%LOCALAPPDATA%Low/VRChat/VRChat` (must be Windows-specific path)
- **Log format**: Regex pattern in `log_monitor/parser.rs` - fragile to VRChat updates

### OSC (Open Sound Control)
- **Protocol**: UDP messages with float parameters (0.0-1.0 normalized ranges)
- **Addresses**: `/avatar/parameters/VL/Cam/*` (see `osc/params.rs` for mappings)
- **State**: `CameraState` tracks last known values, updated incrementally
- **Snapshots**: Frozen copies of state associated with screenshot timestamps

### File System Permissions
- Tauri allowlist in `tauri.conf.json` restricts FS access to `$LOCALDATA` and `$PICTURE` scopes
- Use Tauri's dialog API (`dialog.open()`) for user-selected paths outside scopes

## Common Gotchas

1. **Thumbnail paths are absolute**: Store in DB, but use `convertFileSrc()` to make them web-safe
2. **Bun vs npm**: This project uses Bun - don't run `npm install`, use `bun install`
3. **SQLite connections**: Use `Database::get_connection()` for thread-safe access via `r2d2` pool
4. **Async in Tauri commands**: Mark with `async` keyword, Tauri handles tokio runtime automatically
5. **Log monitor cursor persistence**: Uses in-memory HashMap - state lost on restart (intentional design)
6. **Windows-only paths**: No cross-platform path handling - app targets Windows exclusively

## Key Files for Reference

- **Main entry**: `src-tauri/src/main.rs` - app initialization, service lifecycle hooks
- **IPC contract**: `src-tauri/src/commands.rs` - full list of frontend-callable commands
- **Config schema**: `src-tauri/src/config.rs` - all user-configurable settings
- **DB schema**: `src-tauri/src/database/schema.rs` - table definitions
- **Component library**: `src/components/ui/` - shadcn/ui primitives (don't edit directly)
- **Spec document**: `docs/SPEC.md` - detailed architecture and requirements

## Development Tips

- Use `tracing::info!`, `debug!`, `warn!` for logging (configured in `main.rs` via env filter)
- Run `cargo check` in `src-tauri/` for fast compilation checks
- Frontend hot-reload is instant via Vite; Rust changes require full rebuild
- Check terminal output in VSCode - Tauri logs both Rust stderr and Vite output together
