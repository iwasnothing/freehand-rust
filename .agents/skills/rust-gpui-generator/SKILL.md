---
name: rust-gpui-generator
description: Generates idiomatic, up-to-date Rust UI code using the GPUI framework (by Zed Industries). Always fetches or references the latest official GitHub repository and docs.rs documentation to handle breaking changes and current API patterns.
---

# Rust GPUI Code Generator Skill

When asked to build, modify, or debug a Rust desktop UI application using **GPUI**, follow this workflow to ensure all generated code uses the latest APIs and idioms.

## 1. Authoritative References (Always Check First)
Before writing any GPUI code, search or reference the following official sources to verify the latest crate version, `Cargo.toml` dependencies (e.g., `gpui`, `gpui_platform`), and any recent API changes:
* **GitHub Repository:** https://github.com/zed-industries/gpui
* **API Documentation:** https://docs.rs/gpui
* **Ecosystem & Examples:** https://github.com/zed-industries/awesome-gpui

## 2. Pre-Generation Checklist
1. **Verify `Cargo.toml` setup:** Check whether the latest release uses crates.io versions or git dependencies, and confirm required companion crates (such as `gpui_platform` or platform-specific features).
2. **Verify core traits & types:** Confirm the current signatures for:
   - `Application::new().run(...)`
   - `Render` trait (`fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement`)
   - Window creation (`cx.open_window(WindowOptions::default(), ...)`)
   - State management (`Entity<T>`, `cx.new(...)`, `cx.notify()`)
   - Event handling (`.on_click(cx.listener(...))`)

## 3. Code Generation Guidelines
* **Use Idiomatic GPUI Styling:** Compose UI trees using GPUI's Tailwind-inspired builder methods on `div()`, such as `.flex()`, `.flex_col()`, `.gap_2()`, `.p_4()`, `.bg(...)`, `.text_color(...)`, `.rounded_md()`, and `.hover(...)`.
* **Reactive State:** Store UI state inside structs owned by `Entity<T>` and call `cx.notify()` inside event listeners whenever state mutates so the view re-renders.
* **Complete, Runnable Output:** Provide:
  1. The `Cargo.toml` dependencies block.
  2. The complete `src/main.rs` implementation.
  3. Brief `cargo run` instructions (and note any OS-specific prerequisites if applicable).
* **Stay Current:** Do not rely on deprecated `ViewContext` / `WindowContext` patterns if the latest `docs.rs/gpui` uses `Window` and `Context<Self>`.

## 4. Example Trigger Prompts
* "Create a simple counter desktop app in Rust using GPUI with increment and decrement buttons."
* "Build a GPUI todo list window with an input state and delete buttons."
* "Update this GPUI snippet to match the latest `docs.rs/gpui` API."
