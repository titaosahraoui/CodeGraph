# Glossary

## Views

**Overview**
The first graph a user sees: the entry file and what it directly depends on, with folders standing in for the files inside them. Built from import edges.
_Avoid_: main graph, full graph

**Folder view**
The files of one folder, how they depend on each other, and what they depend on (or are used by) one hop outside the folder. Built from import edges.

**File view**
The functions and classes defined in one file, the calls among them, and the calls crossing into or out of the file one hop away. Built from call edges.

**Workflow**
The ordered chain of calls downstream of one chosen function (the root), with step numbers and control-flow context. The deepest level; reached by "trace from here".
_Avoid_: flow, call tree

**Expand**
Revealing what sits behind one node in place: a folder opens into its files, a file shows its own direct dependencies. Only that node grows; the rest of the graph is untouched.

## Relationships

**Import edge**
"File A depends on file B": A imports something from B. Imports of libraries (anything that is not a file of the project) are not import edges.

**Library**
Anything imported that is not a file of the project (a package, a runtime built-in). Libraries never appear as nodes or edges in the overview, folder view or file view.
_Avoid_: external (reserved for call targets outside the project)

**Lazy import**
An import edge made when the code runs rather than when the file loads (a dynamically imported page). Drawn dashed.

**Render edge**
"Component A renders component B": B appears as an element in A's markup. Weighs the same as a call edge in the file view.

**Used by**
The incoming side of a file view: the files whose functions call, or whose components render, something defined in the focused file.

**Call edge**
"Function A calls function B" at a specific place in A's body.

**Hop**
One edge away from the node in focus.

## Architecture

**Role**
What part a file plays in the project's architecture (controller, service, registry, router, middleware, page, component, …), recognised from file and folder names. A role decides only colour and column; it never creates or hides an edge.
_Avoid_: layer, type

**Mixed**
The role of a folder whose name matches no role and whose files don't share one.

**Unreached file**
A project file that no entry point reaches through import edges: dead code, a script, or something only tests use.

**Explorer**
The sidebar's tree of the project's folders and files; choosing an item opens its view on the canvas.
