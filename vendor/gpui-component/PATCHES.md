# gpui-component 0.9.0 local patches

This directory is a path-patched copy of `gpui-component` 0.9.0.

Files renders its desktop UI at a single 12 px chrome text size. Upstream uses
Tailwind-style `xs` (12 px), `sm` (14 px), `base` (16 px) and larger helpers for
buttons, inputs, menus, dialogs, tables, tabs, tooltips and related controls.
The patch mechanically replaces those chrome text helpers and static text sizes
with `gpui::px(12.)`, and forces `Theme::update` to use 12 px for both the regular
and monospace base sizes.

Rich text, Markdown and code-document rendering under `src/text/` is intentionally
excluded from the mechanical replacement because document headings and code
layout are content typography, not application chrome. Per-folder file-name size,
global accessibility scaling and user-selected scaling remain explicit runtime
settings in the application.

When upgrading `gpui-component`, regenerate this directory from the new registry
source and reapply the same UI-size policy.
