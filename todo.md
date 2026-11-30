ProClip — Project Context
1. What is ProClip?
ProClip is a lightweight, fast, extensible, UI-independent clipboard manager for Linux, designed as a better alternative to cliphist.
It is NOT a GUI application or launcher.
It is a clipboard engine that handles clipboard monitoring, history, storage, search, permanent snippets, and clipboard restoration.
Users interact with ProClip through their preferred frontend, such as:
- Walker
- Rofi
- Wofi
- Custom scripts or applications
ProClip should never force users to use a particular UI. Users should be able to integrate it into their existing desktop workflow.
Core philosophy: One clipboard engine, any interface.
2. Target environment
- Fedora Linux
- Wayland-first
- Hyprland compatibility
- ML4W desktop environment
- Linux launcher integrations
3. Technology direction
Preferred stack:
- Rust: Core clipboard engine and background daemon.
- SQLite: Clipboard metadata, history and permanent snippets.
- SQLite FTS5: Fast full-text search.
- Filesystem: Binary storage for images, GIFs and other clipboard content.
- wl-clipboard: Initial Wayland clipboard integration.
- Unix domain sockets: Communication with the running daemon.
- CLI: Public interface for scripts and frontend integrations.
- JSON: Structured responses for frontend developers.
- systemd user service: Background daemon management.
Expose both CLI and IPC interfaces. Keep frontend integrations independent of internal implementation.
4. Clipboard content support
ProClip should support:
- Plain text
- HTML
- PNG
- JPEG
- GIF (preserve animation)
- Other MIME types where practical
Use MIME-aware storage. Avoid unnecessarily converting original clipboard content.
Implement content hashing and deduplication to prevent duplicate storage.
5. Two types of clipboard storage
A. Temporary clipboard history
- Automatically capture copied content.
- Store recent clipboard entries.
- Support text, images and GIFs.
- Search history instantly.
- Allow individual deletion.
- Automatically clean up old entries based on configurable retention policies.
- Support duplicate detection.
B. Permanent clipboard entries
- Users can pin any history item.
- Pinned entries never expire automatically.
- Permanent entries should be searchable independently.
- Unpinning should return an entry to normal history retention.
- Avoid creating duplicate copies when an entry is pinned.
6. Keyboard workflow
The desired default shortcuts for the user's Hyprland configuration:
- SUPER + V: Open temporary clipboard history.
- SUPER + SHIFT + V: Open permanent text snippets.
These shortcuts belong to the user's desktop configuration, not the core engine.
The engine should remain independent of any particular keyboard shortcut.
7. Important UX principles
ProClip must prioritize:
1. Speed: Search and retrieve clipboard entries with minimal latency.
2. Lightweight operation: Minimal RAM and CPU consumption, especially when idle.
3. Instant availability: Clipboard monitoring should work continuously in the background.
4. Keyboard-first interaction: Every essential operation should be accessible without a mouse.
5. Frontend independence: No mandatory GUI.
6. Privacy: Local-first storage, configurable exclusions and private mode.
7. Reliability: Never silently lose pinned entries.
8. Simplicity: No unnecessary animations, background processing or bloated dependencies.
Hidden UX features worth implementing
- Instant search with fuzzy matching.
- Recent items sorted by most recent clipboard activity.
- Smart duplicate detection.
- Pinned entries excluded from automatic expiration.
- Configurable history limits and storage limits.
- Per-application clipboard exclusions.
- Sensitive content detection for passwords, tokens and credentials.
- Private mode to pause clipboard monitoring.
- Separate filtering for text, images, GIFs and other content.
- Fast thumbnail generation and caching.
- Search results should return metadata first, with binary content loaded only when needed.
- Graceful recovery if the daemon restarts.
- Clipboard history should survive reboots.
- A selected entry should be restored to the clipboard without modifying unrelated entries.
- Frontends should be able to retrieve stable entry IDs rather than relying on list positions.
8. Future feature: Automatic paste
Not part of the initial implementation, but the architecture must allow it.
When a user selects an entry:
1. Restore the selected clipboard content.
2. Optionally return focus to the previously active application.
3. Optionally simulate paste into that application.
Keep paste automation behind a separate, pluggable backend because Wayland input injection has additional restrictions.
9. Future feature: Text expansion / autocomplete
Example:
;name → Pranav
The user configures shortcuts and their corresponding expansions.
Other examples:
- ;email → Email address
- ;gh → GitHub profile
- ;addr → Saved address
- ;sig → Email signature
This is deterministic text expansion, not AI autocomplete.
It should eventually work system-wide, without requiring users to open the clipboard picker.
The initial version should not implement this feature, but the data model should leave room for it.
10. Frontend integration
ProClip must expose a stable public API.
Example CLI commands:

bash
proclip history
proclip search "github"
proclip permanent
proclip pin <id>
proclip unpin <id>
proclip delete <id>
proclip copy <id>
proclip clear
Structured output:

bash
proclip history --format json
proclip search "hello" --format json
Advanced integrations can use a Unix domain socket.
Walker and Rofi should be thin frontend integrations. They should not implement their own clipboard storage or monitoring.
Different frontends can expose different UX capabilities while using the same engine.
For example:
- Walker can show a hover-based pin action.
- Rofi can offer pinning through keyboard shortcuts.
- Custom frontends can implement their own visual presentation.
11. Initial development scope
Build in this order:
1. Rust clipboard daemon.
2. Wayland clipboard monitoring.
3. Text history storage.
4. SQLite database and search.
5. CLI interface.
6. Pinning and permanent snippets.
7. Image support.
8. GIF support.
9. Unix socket API.
10. Walker and Rofi integrations.
Do not start with a custom GUI.
12. Project identity
Name: ProClip
Description: A lightweight, UI-independent clipboard engine for Linux.
Tagline: One clipboard engine. Any interface.
The goal is to create a genuinely better alternative to cliphist, not another clipboard GUI.
Prioritize performance, reliability, modular architecture, excellent developer experience and seamless integration with existing Linux launchers.