# Screenshots and demo GIF

All images in this folder are **real renders of the actual v0.1.0 app** —
nothing here is mocked up, AI-generated, or drawn by hand.

## How they were captured

- Machine: the same Linux VM used for development (no real desktop).
- Display: Xvfb virtual display, 1280x800. No window manager was
  running, so the screenshots have no title bar or window border.
- The app was run with a small fixture home directory (5 sample files:
  `report-2026.pdf`, `photo-vacation.jpg`, `notes.txt`,
  `invoice-0042.xlsx`, `sub/document-final.docx`) under a temporary
  `HOME`, so no real user data appears in any image.
- The search box was focused with `xdotool windowfocus`, the query was
  typed with `xdotool type`, and the screen was captured with
  `import -window root` (ImageMagick). Images are cropped to the app
  window (720x490).
- The demo GIF was recorded the same way: `ffmpeg` x11grab of the
  window area while typing `rep` letter by letter, converted to GIF
  (10 fps, 720 px wide, 9.9 s).

## Files

| File | What it shows |
|---|---|
| `empty-dark.png` | First run, dark theme, empty search box |
| `search-dark.png` | Query `rep`, dark theme, 1 result (`report-2026.pdf`) |
| `search-light.png` | Same query, light theme |
| `settings-dark.png` | Settings panel, dark theme |
| `demo.gif` | Typing `rep` and the result appearing instantly |

## How to re-capture on a real desktop

```sh
# 1. Build the release binary and index a folder of sample files.
cargo build --release

# 2. Run the app, press Ctrl+Alt+Space, type a 3-letter query.
# 3. Screenshot the window (Print Screen, or your OS screenshot tool).
# 4. For the GIF: record the screen for 10–30 seconds while typing
#    the query (OBS Studio, or `ffmpeg -f x11grab` on Linux),
#    then convert to GIF. No sound, no real user data.
```

Re-capture on a real desktop before the public launch if possible —
these Xvfb captures prove the UI renders and works, but a real desktop
screenshot (with title bar, proper window size, and a tray icon) looks
better in the README and in launch posts.
