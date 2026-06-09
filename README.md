# mdv

`mdv` is a tiny markdown viewer with polished built-in themes.

## Features

- GFM features enabled
- Minimal, readable default style
- Multiple light, dark, and high-contrast themes
- Watch mode

## Install

`cargo install --path .`

## Usage

- One‑off render:
  - `mdv [-t THEME] README.md`
  - Renders to a temp HTML file and opens it in your browser.
- Watch and live‑reload:
  - `mdv -w [-t THEME] README.md`
  - Serves at `http://127.0.0.1:<port>/`, opens it in your browser, and reloads on save.

## Themes

Select a built-in theme using `-t, --theme` (default: `minimal`):

- `minimal` — neutral defaults; follows system color scheme
- `light` — light background, subtle borders, blue links
- `dark` — dark background (GitHub-like), readable contrast
- `github` — light GitHub-style palette
- `sepia` — book-like warm palette
- `solarized-light` — Solarized Light
- `solarized-dark` — Solarized Dark
- `nord` — cool low-contrast dark palette
- `dracula` — vivid dark palette
- `gruvbox-dark` / `gruvbox` — warm terminal-inspired dark palette
- `catppuccin` — soft dark pastel palette
- `high-contrast` / `contrast` — maximum contrast dark palette
- `paper` — neutral document-style light palette
- `slate` — crisp blue-gray dark palette
