# Outtake

A native Rust video editor and screen recorder for Linux and Windows. Record with separately controllable sources, edit a layered timeline, and export the finished video.

![Outtake editing Orbital Studio with the media library, live picture preview, layered timeline and audio waveform](docs/screenshots/editor.webp)

*Outtake 0.2.6 running an original three-shot CGI product study.*

## Download

Get the latest packaged build from [Releases](https://github.com/Quang-APP/outtake/releases).
On Linux, extract the archive and run `./install.sh` (no sudo). On Windows, use a setup executable when one is available, or build using the instructions below.

## What you can do

- **Record:** screen or gameplay, microphone, call audio and camera as separate sources; replay buffer and markers.
- **Edit:** multi-layer timelines, keyframes and curves, effects, transitions, masks, tracking, titles and audio; export presets for YouTube, TikTok and Steam.
- **Automate:** local English and Vietnamese subtitles, portrait reframing, pause removal, click zooms, before/after wipes and timelapses.
- **Annotate:** screenshots with arrows, rectangles, numbered callouts and text.

## Edit your video

![A selected video clip showing its colour grade, transform controls and picture effects](docs/screenshots/colour.webp)

Select a clip to adjust its transform, colour, masks and effects. Stack picture, text and sound tracks; trim and split clips, mark key moments and animate properties without overwriting source footage.

![Text editing, preset shelf and keyframes on a selected title clip in Outtake](docs/screenshots/titles.webp)

Customize title presets, fonts, colour and animation. Diamond markers on the timeline show actual keyframes.

**AI editing:** Use **Connect to AI** in the top bar or Settings → AI / MCP to choose a local client and project scope, review and authorize the connection, and automatically test the installed server. See [MCP.md](MCP.md).

## On-demand MCP for AI agents

![Outtake's local AI and MCP setup prompt with client and explicit project folder selection](docs/screenshots/mcp.webp)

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
