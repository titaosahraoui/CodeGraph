<p align="center">
  <img src="docs/images/banner.png" alt="Maintrail: open a codebase and see what calls what, in what order, and under which conditions" width="100%">
</p>

<p align="center">
  <a href="https://github.com/titaosahraoui/Maintrail/actions/workflows/ci.yml"><img src="https://github.com/titaosahraoui/Maintrail/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI status"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-34d399" alt="MIT license"></a>
  <img src="https://img.shields.io/badge/platform-Windows-58a6ff" alt="Platform: Windows">
  <img src="https://img.shields.io/badge/status-early%20development-f59e0b" alt="Status: early development">
  <a href="CONTRIBUTING.md"><img src="https://img.shields.io/badge/PRs-welcome-a78bfa" alt="Pull requests welcome"></a>
</p>

<p align="center">
  <a href="https://github.com/titaosahraoui/Maintrail/releases/latest/download/Maintrail-setup.exe">Download</a> ·
  <a href="https://maintrail.vercel.app">Website</a> ·
  <a href="#install">Install</a> ·
  <a href="#use-maintrail">Use it</a> ·
  <a href="#read-the-graph">Read the graph</a> ·
  <a href="#supported-languages">Languages</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#contributing">Contributing</a>
</p>

Maintrail is a desktop app that turns a local Rust, TypeScript/JavaScript or Python project into an interactive map. Start from the files your program begins in, open the parts you care about, then trace any function to see everything it sets in motion.

It reads your source without running it, and the analysis happens on your machine.

![A workflow traced from main: numbered calls, a loop, an awaited call, a recursive function, and the source of the selected function](docs/images/workflow.png)

## What you can do

- **Get your bearings in an unfamiliar project.** The overview starts at the entry files and shows what they depend on. Expand only the files and folders you want.
- **Follow a workflow.** Pick a `main`, a route, a command or any function and see its calls numbered in order, with loops, conditions and awaited calls marked.
- **Find recursion.** Cycles are listed and highlighted on the graph.
- **See who uses a file.** The file view puts its callers on the left and what it calls on the right. TypeScript files are split into compartments (public API, internal, module init, types, config), with unconnected declarations in the Static declarations rail and a **Types** toggle for type references.
- **Check the source.** Select a node for its signature, code, callers and calls, or open it in VS Code.
- **Share what you found.** Export the graph as SVG, PNG or JSON.

<table>
  <tr>
    <td width="50%"><img src="docs/images/overview.png" alt="Overview of the Maintrail repository with App.tsx and the map folder expanded"><br><b>Overview.</b> Entry files and what they depend on.</td>
    <td width="50%"><img src="docs/images/file-view.png" alt="File view of LegendPopover.tsx: its symbols in compartments, its caller on the left, what it calls on the right, and unconnected declarations in the Static declarations rail"><br><b>File view.</b> One file sorted into compartments, its callers and what it calls.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/images/cycles.png" alt="Cycles tab with the recursive function retry highlighted and everything outside its cycle dimmed"><br><b>Cycles.</b> Select one to bring it forward.</td>
    <td width="50%"><img src="docs/images/light.png" alt="A workflow in the light theme, grouped by container: the methods of Session share a box"><br><b>Light theme.</b> Switch from the activity bar or status bar.</td>
  </tr>
</table>

## Install

**[Download Maintrail for Windows](https://github.com/titaosahraoui/Maintrail/releases/latest/download/Maintrail-setup.exe)** and run the installer. 64-bit Windows is the only platform it is built and tested on today.

The installer isn't code-signed, so Windows SmartScreen may say "Windows protected your PC". To continue, choose **More info**, then **Run anyway**. The [release notes](https://github.com/titaosahraoui/Maintrail/releases/latest) show how to check your download first.

To see what it does before installing, try the Demo on the [website](https://maintrail.vercel.app).

## Build from source

### Prerequisites

| Tool | Version |
| --- | --- |
| [Node.js](https://nodejs.org/) | 22.12 or newer |
| [pnpm](https://pnpm.io/installation) | 11 |
| [Rust](https://rustup.rs/), MSVC toolchain | 1.94 or newer |
| [Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) | With **Desktop development with C++** |
| [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) | Already included in Windows 11 |

Tauri's [Windows setup guide](https://v2.tauri.app/start/prerequisites/) covers the last three in detail.

### Build and install the app

```powershell
git clone https://github.com/titaosahraoui/Maintrail.git
cd Maintrail
pnpm install
pnpm tauri build
```

Then run the installer from `target\release\bundle\nsis\`.

### Or run it in development mode

```powershell
pnpm tauri dev
```

The first run compiles the Rust code and takes a few minutes. `pnpm dev` on its own starts only the web frontend, which can't analyze projects without the desktop shell.

## Use Maintrail

### Try it on the sample project

1. [Download the source](https://github.com/titaosahraoui/Maintrail/archive/refs/heads/main.zip) and extract it, or use your clone.
2. Choose **Open Folder** and select `crates/maintrail-core/tests/fixtures/rust_project` inside it.
3. Open the **Entry points & search** tab (the magnifier) and select `main`.
4. Select `login` in the graph to see its source, callers and calls.

You should see the graph from the screenshot at the top of this page.

### Work with your own project

| To do this | Do that |
| --- | --- |
| Expand a file or folder on the map | Select the **▸** on its card |
| Open a file or folder view | Double-click its card, or select it in the Explorer |
| Show type-only imports and type references | Turn on **Types** in the toolbar |
| Trace a function | Select it in **Entry points & search**, or select its node and choose **Trace from here** |
| Show more or fewer levels of calls | Move the **Depth** slider, or turn on **Unlimited** |
| Tidy a large workflow | Set **Group** to **File** or **Container** (a class, component, hook or object), then double-click a group to collapse it |
| Go from a workflow to one of its files | Double-click the header of a **File** group, or click **Open file view** in the details panel |
| Find recursion | Trace a workflow, then open the **Cycles** tab |
| See the whole project at once | Choose **Full graph** |
| Go back and forward | <kbd>Alt</kbd>+<kbd>←</kbd> and <kbd>Alt</kbd>+<kbd>→</kbd>, or your mouse's side buttons |
| Open a file in VS Code | Double-click it in the Explorer (needs the `code` command on your PATH) |
| Pick up your edits | Select the refresh button in the Explorer |
| Save the graph | Choose a format under **Export…** |

## Read the graph

<img src="docs/images/legend.png" alt="Maintrail's legend of edge kinds, edge modifiers and node markers" width="290" align="right">

Each arrow is one kind of relationship:

| Edge | Meaning |
| --- | --- |
| **call** | Calls a function or method |
| **render** | Renders a component |
| **instantiate** | Creates an instance of a type |
| **dispatch** | Calls through a trait or interface |
| **wire** | Passes something on to run later, such as an event handler |
| **typeRef** | Refers to a type |

The marks on an arrow add detail:

| Mark | Meaning |
| --- | --- |
| `1`, `2`, `3` | Order of the calls inside the caller |
| Dashed line | Happens only under some condition |
| `⟳` | Runs in a loop |
| `⏱` | Is awaited |
| `↺` | Goes back to a function already on the path |
| Faded line | Matched by name, not confirmed |

Choose **Legend** on the canvas to see this in the app.

<br clear="right">

## Supported languages

| | Files | Entry points it finds | Language server |
| --- | --- | --- | --- |
| **Rust** | `.rs` | `main`, route attributes such as `#[get]`, Tauri commands, tests | rust-analyzer |
| **TypeScript and JavaScript** | `.ts` `.tsx` `.js` `.jsx` `.mjs` | `index` and `main` modules, Express routes, Next.js routes, React roots, tests | typescript-language-server |
| **Python** | `.py` | `if __name__ == "__main__"`, FastAPI and Flask routes, tests | pyright |

### Language servers make the graph more accurate

Maintrail shows a graph right away by matching calls by name. If a language server is installed, it then confirms, corrects or adds links in the background. On this repository, that reduced unconfirmed links from 3,962 to 551 out of 4,396.

The **Language servers** tab shows which servers you have and installs missing ones. The Python and TypeScript servers need Node.js. Installing a server downloads it from GitHub or npm.

### Restricted Mode

For TypeScript, opening a file or a symbol's details requests inferred return types on demand. Maintrail adds them after `→` and keeps documented summaries intact. If a server stops responding, **Language Servers** shows how many calls it answered. Verified results stay visible and the remaining calls use name matching.

Projects open in **Restricted Mode**. Rust build scripts and procedural macros stay off. Maintrail skips rust-analyzer when it cannot verify Cargo or toolchain settings. Pyright stays off because it can run Python from the project directory. TypeScript requires a bundled TypeScript 6 installation. All views remain available through static analysis.

Choose **Trust project** in the notice or click **Restricted Mode** in the status bar to retry with project code enabled, including Python from `.venv`. Trust only code you would be willing to run.

## How it works

```mermaid
flowchart TD
    A[Your project] --> B[Parse source files with tree-sitter]
    B --> C[Match calls by name]
    C --> D[(Graph)]
    L[Language servers] -. confirm, correct or add links .-> D
    D --> E[Interactive map]
```

The engine is written in Rust and does all the analysis. [Tauri](https://tauri.app/) connects it to a React interface that draws the graph with [React Flow](https://reactflow.dev/) and [ELK](https://eclipse.dev/elk/).

| Path | Contents |
| --- | --- |
| `crates/maintrail-core/` | Parsing, call matching and graph building |
| `crates/maintrail-lsp/` | Language server support |
| `src-tauri/` | Desktop shell |
| `src/` | User interface |
| `docs/` | [Design](docs/design.md), [decision records](docs/adr/) and [specs](docs/specs/) |

## Known limits

- The graph shows what the code can do, not a recording of what happened in a real run. Some links may be missing or wrong, especially unconfirmed ones.
- Code generated by macros isn't analyzed.
- Calls into libraries are left out, so you see only your own project.
- Maintrail is designed for projects of up to about 5,000 source files. Files over 2 MB are skipped.

Planned work is in the [open issues](https://github.com/titaosahraoui/Maintrail/issues).

## Contributing

Bug reports, fixes and ideas are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) for setup, tests and pull request rules, and please follow the [Code of Conduct](CODE_OF_CONDUCT.md). Report security problems as described in [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE)
