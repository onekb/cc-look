# Changelog

All notable changes to this project will be documented in this file.

## [2.0.0-beta.1] - 2026-12-06

### Breaking Changes
- Complete rewrite from Electron + MITM Proxy to **Tauri v2 (Rust) + React 19** zero-proxy architecture.
- Removed HTTPS MITM proxy, self-signed CA certificate generation, and `sql.js`.
- Legacy v1.3.11 code is archived on the `v1-legacy` branch.

### Added
- **Zero-Proxy Sidecar Ingest Engine**: Local `axum` webhook receiver (`:5055`), `< 3ms` Rust stdlib `cclook-hook` CLI shim, native incremental JSONL `notify` file watcher, and OpenCode native SSE subscriber.
- **Five Official Agent Adapters**: One-click lossless Hook/Plugin install & uninstall for **Claude Code**, **Codex CLI**, **Antigravity**, **ZCode**, and **OpenCode**.
- **Single-Window Multi-Card Desktop HUD**: Adaptive smooth typewriter reveal (true per-token for OpenCode), thinking/text/tool call preview, waiting-approval coral pulse alert + native OS notification.
- **SQLite WAL Storage (`rusqlite`)**: Concurrent writes, split summary/detail loading, automatic retention cleanup, and 7-day token/cache analytics.
- **Structured Timeline View & Demo Simulator**: Collapsible thinking cards, tool call/result pairing, Markdown/JSON export, and built-in one-click simulation mode.

## [1.0.0] - 2026-03-06

### Added
- Initial Electron release with local HTTP/MITM proxy and floating window.
