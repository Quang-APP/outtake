# Outtake MCP · AI editing, on demand

Outtake's MCP server is a separate, native Rust **stdio** tool. It is not a daemon, has no HTTP listener, and does not add a background process to the desktop app. The MCP host launches `outtake-mcp` as a child for its session; hosts may eagerly launch configured servers, so the idle process is deliberately small and blocks on stdin. It exits on EOF. FFmpeg, GPU rendering, and optional installed Whisper transcription run only in the sibling `outtake-mcp-media` worker when explicitly requested.

## Install and configure

Install the normal Linux package (`./install.sh` after extracting); the broker is `~/.local/bin/outtake-mcp` and the worker lives beside the actual executable at `~/.local/lib/outtake/outtake-mcp-media`. On Windows both executables are in `%LOCALAPPDATA%\Programs\Outtake`. No service startup or administrator permission is needed. On Linux, updates atomically switch the stable installation path while retaining earlier managed payloads so a running editor or worker can finish safely. Keep the MCP client command on the stable path shown above; the in-app setup does this automatically. To remove retained payloads, close Outtake and the MCP client, run `./install.sh --remove`, then install the current bundle; projects and settings remain. Stop the MCP host before upgrading on Windows.

Provide one or more explicit `--root` directories. Relative paths work only with one root; absolute paths are required when several roots are configured. Include the folders holding project, assets, and desired exports. Use narrow directories, not your whole home drive.

### Set up from the desktop app (recommended)

Open the **Connect to AI** link icon in the top bar or **Settings → AI / MCP**. Choose a local MCP host and explicitly select the project folder it may access (or choose the current saved project's folder). Press **Connect to AI** in the footer. Outtake reviews the exact target configuration file and project scope without writing. Close the AI client if it is open, check the review, then press **Allow and connect** to authorize only this entry. Existing config bytes are backed up beside the file, unrelated settings are preserved, and a stale review or unrelated/customized Outtake entry is refused. Symbolic-link paths, malformed or nonstandard JSON, and unsupported structures require manual setup. The app never automatically reads client config contents on startup or opens client credentials.

After a successful write (or if the entry already matches), Outtake runs a short local handshake with the installed broker, checks MCP initialization, tools and app information, closes stdin, and requires a clean exit. **Configured** means the local entry was saved; restart or reload your AI client if it is open. The handshake does not connect to the AI host or start FFmpeg/GPU, and no server starts just by opening the dialog. For other clients or manual setup, open **Manual configuration** and choose **Copy configuration**, **Copy setup command** (Codex/Copilot) or **Copy launch command**. The optional **Test connection** is in this section.


| Host | Global configuration |
| --- | --- |
| Codex CLI / local desktop agent | `$CODEX_HOME/config.toml` or `~/.codex/config.toml` |
| Claude Desktop | Linux: `$XDG_CONFIG_HOME/Claude/claude_desktop_config.json` (default `~/.config/Claude/...`); Windows: `%APPDATA%\Claude\claude_desktop_config.json` |
| Cursor / Grok Build | `~/.cursor/mcp.json` |
| GitHub Copilot CLI | `$COPILOT_HOME/mcp-config.json` or `~/.copilot/mcp-config.json` |
| Other local MCP clients | Copy the stdio configuration manually |

This is local stdio, not a remote MCP endpoint for a website. A successful test verifies the broker; ask the AI host itself to list Outtake tools after restarting. The chosen scope limits project/media/export paths, not the AI client's other permissions or an OS sandbox. Save the original project, have the agent edit a new saved file, and reopen it in Outtake to view changes. The app and broker do not share a live editing session.

### Codex CLI

```sh
codex mcp add outtake -- "$HOME/.local/bin/outtake-mcp" --root "$HOME/Videos/Editing"
```

Or add a local stdio entry in the Codex configuration:

```toml
[mcp_servers.outtake]
command = "/home/YOU/.local/bin/outtake-mcp"
args = ["--root", "/home/YOU/Videos/Editing"]
```

### MCP host JSON (Claude Desktop and similar)

```json
{
  "mcpServers": {
    "outtake": {
      "command": "/home/YOU/.local/bin/outtake-mcp",
      "args": ["--root", "/home/YOU/Videos/Editing"]
    }
  }
}
```

Use actual paths; on Windows double backslashes in JSON. Do not use an HTTP URL. Supports MCP handshake versions **2025-11-25, 2025-06-18, 2025-03-26, and 2024-11-05**; newer SDKs that negotiate legacy handshake can use it. No claim of the 2026-07-28 stateless lifecycle. Text content is available for all versions; recent versions also get structured JSON, and previews return a real PNG image content block.

## Workflow for an agent

1. Call `app_info` and `effect_catalog`. Open an existing **saved, native** project via `project_open`, or create one via `project_create`. Start with `project_summary`, then paginate `project_inspect` for clip, track, media, markers, or inspect an object by stable ID.
2. Import actual local assets via `asset_import`, which probes real duration, streams, dimensions and codec using the same native FFmpeg code as Outtake. If an asset moved, `asset_relink` validates types, stream references and source ranges. No media is moved or deleted.
3. Use `edit_batch` with the current `expected_revision`. Prefer `dry_run:true` first: it reports predicted IDs and project summary without saving. Replay identical valid operations when satisfied. Commit all or nothing; failed operations don't change the project, stale revisions are rejected, and up to 32 committed snapshots are undoable/redoable. Use separate calls or predicted IDs for newly created objects. Clips, links, trim, cut, roll, slip, pace, move, duplicate, markers, track operations, text, shapes, adjustment clips, visual/sound effects, masks, transitions, keyframes, and audio fades are native Outtake operations.
4. `timeline_helper` calls native punch, before/after wipe, reshape, and zoom-to-click helpers; `media_analysis_start` exposes motion, point tracking, silence, tempo/beats and optional installed Whisper transcription. Analysis outputs are advisory; use explicit edits/keyframes after reviewing them. `audio_analyze` measures decoded source RMS/peak (not loudness/true peak). SRT import creates a fresh subtitle track with per-word timing; export selected text track as SRT. Transcription never downloads a model: install one in the GUI first. No recording or camera/microphone control.
5. `project_validate` checks native structural constraints, source references, file access, visual gaps and audible tracks. Uncovered picture ranges may intentionally show the background. `render_start` produces a real native PNG frame, GIF, MP4 (H.264/HEVC/AV1 when supported by the installed encoder), or mixed WAV, not a placeholder. Specify modest even preview dimensions (e.g. 640×360) and use `render_status` to poll. `read_preview` returns actual image contents for vision-capable agents (3 MiB limit); inspect before final export. Sound-only export does not initialize the GPU.
6. `project_save` writes a **new** .outtake path; atomic no-overwrite publication prevents silently replacing source projects or a concurrently written GUI file. Open that copy in Outtake to continue manually. Never work on unsaved GUI edits: the MCP project is independent, not live GUI state.

### Example: native title card

```json
{"name":"Example","width":1280,"height":720,"fps":{"n":30,"d":1}}
```

Pass this to `project_create`, then inspect IDs/revision (a fresh project has picture track IDs 1 and 2). Example `edit_batch` arguments:

```json
{
  "expected_revision": 1,
  "dry_run": true,
  "operations": [
    {"op":"project_settings","background":[0.03,0.06,0.12]},
    {"op":"add_shape","at":0,"duration":3,"track_id":1,"figure":"Box","fill":[0.05,0.24,0.35,1],"width":1.5,"height":0.7},
    {"op":"add_text","at":0,"duration":3,"track_id":2,"text":"Hello Outtake","size":0.09,"color":[1,1,1,1]},
    {"op":"add_marker","at":1.5,"name":"Review frame"}
  ]
}
```

Apply the same batch with `dry_run:false` and the same current revision, then render:

```json
{"path":"preview.png","expected_revision":2,"kind":"Picture","start":1.5,"width":640,"height":360}
```

Poll `render_status`, then call `read_preview` with `{"path":"preview.png"}`.

## Important limits and security

- Timeline values in MCP operations are seconds unless explicitly labeled **native ticks**. Native inspector objects and animation key times use 240,000 ticks/second; animation keys are clip-local. An animation can be a constant or an array, e.g. `[{"t":0,"v":0},{"t":240000,"v":1,"ease":"Soft"}]`. Positions/shapes are measured in picture heights; opacity is 0–1, audio gain dB.
- Existing paths and destination parents are canonicalized under configured roots. Embedded media, LUTs and recording notes are checked before export; local FFmpeg restricts nested protocols/container formats, external SVG image references are disabled. This is an application-level scope, **not** an OS sandbox against an adversarial process racing filesystem changes. Only open trusted media/projects, use narrow roots, and employ OS isolation if needed.
- Native file reads, previews, analysis ranges and request sizes are bounded. Temporary worker data stays in a private directory and is discarded at completion/cancellation. A render is finalized only when status is polled; closing stdin cancels outstanding work. On Linux, parent-death signal kills the direct worker if the broker is abruptly killed; normal EOF/cancellation kills its private process group. Windows normal cancellation kills the direct worker; an abruptly killed host OS process is not equivalent to a graceful stdin close.
- The tool does **not** expose remote network transport, automatic model downloads, arbitrary shell commands, unrelated folders, screen/camera/microphone capture, live GUI editing, or the separate screenshot annotation window. Create a native still project with shape/text/masks and render PNG for equivalent offline graphics. Final export quality depends on source assets, native encoder availability, and the editing decisions made by the agent. Review previews and re-open saved copies.
- Do not ask an agent to overwrite source footage. All saves/exports use new names. Keep source footage and projects in configured folders, and review changes before using them.
- The native broker is independent of media dependencies. Build from source with `cargo build --release -p outtake-mcp` for core-only editing; to enable media tools, build app libraries as documented, then `cargo build --release -p outtake -p outtake-mcp --features outtake-mcp/media`. Both binaries must be installed together. Core-only mode reports worker unavailable instead of initializing devices.

- Native media workers are short-lived and may use substantial RAM while actively decoding, compositing, encoding, or transcribing. Memory depends on source resolution, simultaneous visible layers, codec, GPU/software rendering backend and the chosen installed Whisper model, not just the export resolution. The broker retains no media decoder or GPU process between jobs. Offline video/export keeps current/transition source lanes plus a short (200ms) next-cut prefetch and releases inactive decoder/effect/image/text/mask/LUT caches. Decode look-ahead adapts to source resolution and active lanes (up to two frames for exact export, up to seven for real-time preview); beyond the ten warm exact lanes, extra layers are decoded without retaining their decoder between frames. Export staging and encoder queues adapt to resolution and hardware/software rendering budgets. These are component-level bounds, not a fixed total-process RSS limit. Output resolution, frame rate, codec/quality settings and audio precision are not reduced. A decode error or timeout during exact export fails the job without publishing a stale frame or silent replacement; real-time preview alone may use a fallback while seeking. For Linux regression measurements, run `python crates/mcp/tests/memory_bench.py /absolute/path/to/outtake-mcp /dedicated/test-directory report.json` (system FFmpeg creates the synthetic test pattern if needed).

## Verify

```sh
cargo build --release --locked -p outtake-mcp
python3 crates/mcp/tests/stdio_smoke.py target/release/outtake-mcp
# After building FFmpeg and the media worker:
cargo build --release --locked -p outtake -p outtake-mcp --features outtake-mcp/media
python3 crates/mcp/tests/stdio_smoke.py target/release/outtake-mcp --media --film
```

The test uses real JSON-RPC over stdio and a generated sine tone/video design, checks rollback and no-clobber, and exercises the real decoder, compositor, image content, audio export, subtitles and GIF. No external assets or music. The optional official SDK integration is `python3 crates/mcp/tests/sdk_smoke.py target/release/outtake-mcp` (requires the official Python `mcp` package). To reproduce the actual self-contained motion demo: `python3 crates/mcp/examples/demo.py target/release/outtake-mcp /path/to/new-demo-directory --film`.
