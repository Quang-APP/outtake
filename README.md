# Outtake

Records your game and cuts the video. For Linux and Windows, in Rust. (Outtake is a working name.)

- **The recorder** is a small window of its own: picture, game, calls and microphone apart from each other, camera as its own film, the last moments kept in memory, marks.
- **The editor**: as many layers as you like, keys with curves on every number, effects, transitions, text, music and sounds, export for YouTube, TikTok and Steam.

## Build

```sh
tools/ffmpeg.sh            # once: FFmpeg's libraries, taken from the installed app
cargo run --release        # the editor
cargo run --release -- --record
packaging/linux.sh         # dist/outtake-…-linux-x86_64.tar.gz
packaging/windows.sh       # dist/outtake-…-windows-x64-setup.exe, from Linux with mingw-w64
```

`tools/ffmpeg.sh linux` and `tools/ffmpeg.sh windows` build those libraries from their sources instead.

## Where things are

| Folder | What |
| --- | --- |
| `crates/core` | The project: clips, keys, undo, times. No picture, no sound, no files. |
| `crates/ff` | FFmpeg, read and written with the graphics card where there is one. |
| `crates/render` | Paints a moment of the project on the graphics card. Effects are WGSL. |
| `crates/sound` | Mixes it, sound effects, made sounds, devices. |
| `crates/engine` | Plays, exports, imports, saves. |
| `crates/record` | Records: PipeWire and X11 on Linux, Windows.Graphics.Capture on Windows. |
| `app` | The windows. All text is English in the code; `app/src/vi.txt` holds the Vietnamese. |

`cargo test --workspace` tests everything that needs no screen.

## Licences

The app is MIT. It loads FFmpeg (LGPL) from separate files in `lib/`, which may be exchanged. No GPL parts. Everything is in `LICENSES.txt`.
