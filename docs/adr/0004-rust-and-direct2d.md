# Rewrite in Rust with a Direct2D user interface

- Status: Accepted
- Date: 2026-12-26
- Supersedes: [ADR 0001](0001-use-winui-3.md)

## Context and Problem Statement

Salt.er 1.x is a WinUI 3 app on .NET. It looks right, but it carries two
runtimes for one small flyout, crashed inside the framework in ways the app
could only work around, and could not make its rounded contents meet the
system's rounded window without light pixels showing in the rim. What should
Salt.er be built with?

## Decision Drivers

- Keep every feature and the approved Windows 11 look.
- Full control over the window: shape, outline, backdrop, focus and position.
- Low memory use and a small download for something that sits in the tray.
- The UI logic must be testable without Windows.
- Installed copies must update to the new version by themselves.
- Screen readers and the keyboard must keep working.

## Considered Options

- Rust with Win32, Direct2D and system composition
- Rust with a UI toolkit (Slint, egui or iced)
- Rust with a web view (Tauri)
- Rust with WinUI 3 through `windows-rs`
- Staying on .NET and WinUI 3

## Decision Outcome

Chosen option: Rust with Win32, Direct2D and system composition, because it is
the only one that controls the window completely and depends on nothing but
Windows.

The flyout is laid out by plain Rust code that produces drawing commands and a
list of controls, and a thin Windows layer draws the commands and feeds in the
input. AccessKit exposes the controls to UI Automation.

### Consequences

- Good: one executable without a runtime, a much smaller download, and less
  memory.
- Good: layout, input and accessibility are tested on any system by driving the
  real flyout code.
- Good: the system alone shapes and outlines the window, so the rim is clean.
- Good: Velopack has a Rust library with the same package format, so 1.x copies
  update without a new installation.
- Bad: every control is our own. Text boxes, focus, scrolling and touch need
  code and tests that WinUI would have provided.
- Bad: new Windows styles have to be followed by hand; `docs/design.md` lists
  the WinUI resources the colours come from.

## Pros and Cons of the Other Options

### A Rust UI toolkit

- Good: ready-made controls.
- Bad: none looks like Windows 11, so the controls would have to be redrawn
  anyway; acrylic and the window shape still need Win32 code.

### Tauri

- Good: the design could be written in CSS.
- Bad: the web view alone uses more memory than the whole app should.

### WinUI 3 from Rust

- Good: the same controls as before.
- Bad: keeps the framework, its size and its crashes.
