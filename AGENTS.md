# Repository Guidelines

## Project Structure

KuroBox is currently a design and prototyping repository for a macOS photo cleanup app.

- `docs/index.html` contains the interactive prototype, including inline CSS, JavaScript, SVG graphics, and sample data.
- `docs/技术架构方案文档.md` describes the proposed Vue, Tauri, Rust, and Swift architecture. The `src/` and `src-tauri/` directories shown in section 2 are planned work.
- `LICENSE` contains the project license.

## Local Development

The prototype requires no dependency installation or build step. Run these commands from the repository root.

- `open docs/index.html` opens the prototype directly on macOS.
- `python3 -m http.server 8000 --bind 127.0.0.1 --directory docs` serves the prototype at `http://127.0.0.1:8000/`. Refresh after edits and press Ctrl+C to stop the server.
- `git diff --check` checks unstaged changes for whitespace errors. Use `git diff --cached --check` after staging.

## Coding Style and Naming

Use two spaces per indentation level in HTML, CSS, and JavaScript. Use kebab-case for CSS classes and custom properties (`.stage-toolbar`, `--accent-red`) and camelCase for element IDs and functions (`btnSettings`, `swipeToggleMark`). Reuse the colors and fonts defined in `:root`. Keep interface copy and architecture updates in Simplified Chinese. No formatter or linter is configured.

## Testing Guidelines

There is no automated test suite or coverage threshold. For prototype changes, check the browser console and manually exercise the affected flows.

- Reload at widths of 839, 840, and 900 pixels to verify the initial single, dual, and desktop views respectively.
- Open a cleanup card, change the selection, and verify the space estimate. Test both cancellation and confirmation with sample data.
- In desktop swipe mode, verify arrow-key navigation and marking. Check that shortcuts pause while settings or cleanup dialogs are open.

## Commits and Pull Requests

History is short. Follow the existing `docs: 新增 macOS 智能照片清理软件技术架构方案文档` example for documentation commits. Use a short scope or type prefix and a concise summary.

In pull requests, describe the change, link any related issue, and list the checks performed. Include before-and-after screenshots for visible changes using sample photos.
