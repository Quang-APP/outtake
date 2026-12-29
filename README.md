# Outtake

Records your game and cuts the video. For Linux and Windows, in Rust. (Outtake is a working name.)

- **The recorder** is a small window of its own: picture, game, calls and microphone apart from each other, camera as its own film, the last moments kept in memory, marks.
- **The editor**: as many layers as you like, keys with curves on every number, effects, transitions, masks, things that follow, text, music and sounds, export for YouTube, TikTok and Steam.
- **Helpers**: subtitles in Vietnamese and English on your own machine, wide to vertical, pauses out, zoom to the clicks, before and after, timelapse.
- **Screenshots** with arrows, boxes, numbers and text drawn on them.

**AI editing:** Use **Connect to AI** in the top bar or Settings → AI / MCP to choose a local client and project scope, review and authorize the connection, and automatically test the installed server. See [MCP.md](MCP.md).

## On-demand MCP for AI agents

Outtake includes a lightweight local stdio MCP broker and a lazy native media worker. See [MCP setup, editing workflow and safety](MCP.md). No background service or GUI startup required.

## Design

See [DESIGN.md](DESIGN.md) for Outtake’s native controls, layout, colors, typography, and visual verification rules.

## Build

```sh
tools/ffmpeg.sh            # once: FFmpeg's libraries, taken from the installed app
cargo run --release        # the editor
cargo run --release -- --record
packaging/linux.sh         # dist/outtake-…-linux-x86_64.tar.xz
packaging/windows.sh       # dist/outtake-…-windows-x64-setup.exe, from Linux with mingw-w64
```

`tools/ffmpeg.sh linux` and `tools/ffmpeg.sh windows` build those libraries from their sources instead. `tools/hear.sh linux` and `tools/hear.sh windows` build the program that writes subtitles (whisper.cpp); without it everything else works.

## Where things are

| Folder | What |
| --- | --- |
| `crates/core` | The project: clips, keys, undo, times. No picture, no sound, no files. |
| `crates/ff` | FFmpeg, read and written with the graphics card where there is one. |
| `crates/render` | Paints a moment of the project on the graphics card. Effects are WGSL. |
| `crates/sound` | Mixes it, sound effects, made sounds, devices. |
| `crates/engine` | Plays, exports, imports, saves, writes subtitles; the helpers. |
| `crates/record` | Records: PipeWire and X11 on Linux, Windows.Graphics.Capture on Windows. |
| `crates/mcp` | Local stdio broker, in-memory native edit sessions and on-demand media worker. |
| `app` | The windows. All text is English in the code; `app/src/vi.txt` holds the Vietnamese. |

`cargo test --workspace` tests everything that needs no screen.

## Licences

The app is MIT. It loads FFmpeg (LGPL) from separate files in `lib/`, which may be exchanged. Subtitles are written by whisper.cpp (MIT), a program of its own in `lib/hear`; its model is downloaded when it is first wanted. No GPL parts. Everything is in `LICENSES.txt`.
