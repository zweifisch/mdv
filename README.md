# mdv

`mdv` is a tiny markdown viewer with polished built-in themes.

## Features

- GFM features enabled
- Mermaid diagrams in fenced `mermaid` code blocks
- Minimal, readable default style
- Automatic OS light/dark theme plus fixed light, dark, and high-contrast themes
- Watch mode

Mermaid diagrams are rendered in the browser and require an internet connection to load Mermaid.

```mermaid
flowchart LR
  Markdown --> mdv --> Diagram
```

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

Select a built-in theme using `-t, --theme` (default: `auto`):

- `auto` / `system` — switches between light and dark styling using the OS/browser color scheme
- `minimal` — neutral defaults; follows system color scheme
- `light` — light background, subtle borders, blue links
- `dark` — dark background (GitHub-like), readable contrast
- `github` / `github-light` / `github-dark` — automatic, fixed light, or fixed dark GitHub palette
- `sepia` — book-like warm palette
- `solarized` / `solarized-light` / `solarized-dark` — automatic, fixed light, or fixed dark Solarized palette
- `nord` — cool low-contrast dark palette
- `dracula` — vivid dark palette
- `gruvbox` / `gruvbox-light` / `gruvbox-dark` — automatic, fixed light, or fixed dark Gruvbox palette
- `catppuccin` / `catppuccin-latte` / `catppuccin-mocha` — automatic, fixed Latte, or fixed Mocha Catppuccin palette
- `high-contrast` / `contrast` — maximum contrast dark palette
- `paper` — neutral document-style light palette
- `slate` — crisp blue-gray dark palette
