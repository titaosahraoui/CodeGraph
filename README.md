# CodeGraph

CodeGraph is a desktop app in development that turns source code into interactive workflow graphs. It helps you explore which functions call one another and follow a path through a codebase.

CodeGraph uses static analysis: it reads source files and infers call relationships without running the application. A graph is an aid to understanding the code, not a recording of what happened during a real run. Some call links may be heuristic when a language server cannot confirm them.

## Development status

The current development slice focuses on Rust. TypeScript/JavaScript and Python analyzers are planned as the project develops. See [the design and delivery plan](docs/design.md) for the intended behavior and roadmap.

## What it does

- Finds entry points such as `main` and, as language support grows, routes and other common starting points.
- Builds a graph of functions, methods, and their calls, with call order and context such as conditions and loops.
- Highlights recursive and mutual call cycles.
- Lets you explore one workflow at a time or view the full project graph.
- Shows source details for graph nodes and can open a location in VS Code.
- Exports the visible graph as SVG, PNG, or JSON.

## Run the desktop app on Windows

### Prerequisites

- Node.js and pnpm
- Rust with the MSVC toolchain
- Microsoft C++ Build Tools with **Desktop development with C++**
- Microsoft Edge WebView2 Runtime

See [Tauri's Windows prerequisites](https://v2.tauri.app/start/prerequisites/) for setup details.

### Start the development app

From the project folder, run:

```powershell
pnpm install
pnpm tauri dev
```

This starts the frontend development server and opens the native desktop window. For the full app, use `pnpm tauri dev`; `pnpm dev` starts only the Vite frontend.

### Build the Windows installer

```powershell
pnpm tauri build
```

The current Tauri configuration builds an NSIS Windows installer.

## Use the app

1. Choose **Open folder** and select a project folder.
2. Wait for analysis to finish. If an entry point is found, CodeGraph opens its workflow.
3. Choose an entry point in the sidebar, or search for a function and select it to use it as the workflow root. Choose **View full graph** to see the project-wide graph.
4. Adjust the depth slider or choose **Unlimited** to show more of the workflow. Group nodes by file or class to make a large graph easier to browse.
5. Select a node to inspect its source details. Use the cycles list to focus on a cycle.
6. Choose **Export** to save the visible graph as SVG, PNG, or JSON. Choose **Re-analyze** after editing project files.

The **Trust this project** option allows language-server features that may run project build scripts or procedural macros. Enable it only for projects whose code you trust.

## Development commands

```powershell
pnpm build          # Type-check and build the frontend
pnpm test           # Run frontend unit tests
cargo test --workspace  # Run Rust workspace tests
```

## Project structure

- `src/` - React and TypeScript desktop interface
- `src-tauri/` - Tauri desktop shell and commands that connect the UI to Rust
- `crates/codegraph-core/` - source scanning, language analysis, call resolution, and graph building
- `crates/codegraph-lsp/` - language-server integration
- `docs/design.md` - product behavior, architecture, and planned delivery slices
