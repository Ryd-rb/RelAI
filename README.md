# RelAI

RelAI opens an existing Windows project as a permanent local relay. Its application modules are checked FluxR 1. The desktop window uses graphite native Windows controls with indigo actions and periwinkle accents. Checked FluxR modules define its screens, actions, and state. Project files stay in their existing checkout. RelAI stores requests, jobs, events, and graph records in `state.sqlite3` under `%LOCALAPPDATA%\RelAI` by default. A transaction commits related changes together, so the scheduler can resume from disk after a restart.

## Run on Windows

Install PowerShell 7 and Codex CLI. The launcher downloads the pinned Windows x64 FluxR host on first use, verifies its SHA-256 digest, and caches it under `%LOCALAPPDATA%\FluxR\releases`. Set `FLUXR_APP_HOST` to an executable path to use a development installation. Sign in to Codex with ChatGPT. From the repository run

```powershell
pwsh -File .\Start-RelAI.ps1
```

Select **Choose folder…** to open an existing project. Each project has its own chat and draft. When switching projects, **Back** or cancelling the folder picker returns you to the previous view with your draft and its destination intact. Press **Enter** for a new line and **Shift+Enter** to send. **Ctrl+Enter**, **Send**, file drops, and the file picker also work. New answers follow the chat while you are at the bottom. Scroll up to keep reading in place during updates. On a touchscreen, drag vertically over a chat message to scroll. With a mouse, drag across message text to select it for copying. The project heading and compact message box stay in place while you read when there is room. Send becomes available when the draft contains text or a file. **Earlier messages** opens the preceding page of history.

On the ROG Xbox Ally X, use a controller mode that exposes XInput. Press D-pad up or down to move focus and left or right to change a choice. **A** activates a focused button or toggles a focused checkbox or multiple-selection item. **B** focuses the message box. **LB** and **RB** scroll. Use the Windows touch keyboard to type. The desktop uses larger touch targets and tightens the sidebar spacing when vertical space is limited.

RelAI shows your messages, its questions, and its answers in the chat. The composer names the question it will answer when one is open. Open questions appear together with their suggested answers. The selected question is marked in the transcript. If several questions are open, choose one in the composer or select **Reply** beside it. **New topic** keeps your draft and clears its reply target. Selecting a suggested answer puts it in the composer so you can edit it before sending.

RelAI finishes work and publishes its answer automatically. Follow up on an answer directly from the transcript, or start a new topic. **Other questions** lets you answer an earlier question while keeping your draft. A follow-up gives the model the selected answer, its user message, and your new instruction. **Request options** lets you update or stop active work. **Agent activity** opens with a request and shows each worker’s assignment, current state, elapsed model wait, recent tool steps, and public progress summaries when provided. You can reopen it on a completed request. The **Activity** workspace keeps the delivery and tool receipts.

When you ask about the open project, RelAI can list its folders, read a text file or search that file for a phrase. Each read appears in Activity. When a turn requests independent project reads or checks the status of several proposed changes together, RelAI collects their receipts and resumes the conversation once. You can ask about a README or build configuration without attaching it. When you answer a question, the session that asked receives your reply alongside the original request and the exact question. If it asked several questions in one turn, it can wait for the remaining replies and combine the answers.

Ask RelAI to edit a supported Git checkout and it applies the checked patch as part of the request in one Windows filesystem transaction. **Review patch** shows each file’s diff and the actual outcome. The checkout revision, affected file versions, and current request revision are checked before writing.

For coding requests, RelAI chooses a short workflow suited to the work. It handles simple lookups directly, traces investigations to their source, checks bugs against a reproduction when available, and uses observable acceptance checks for changes. For substantial edits it reviews the diff against the request and project rules and reports which checks ran. The defaults adapt techniques from [Lauren Tan’s PStack](https://github.com/cursor/plugins/tree/398a4386fc824cb5e5aa538b156fccc93c73857a/pstack), [Matt Pocock’s Skills](https://github.com/mattpocock/skills/tree/fe3b143d813e0d9f0b22531e4e4c5f239745d643), and [Addy Osmani’s Agent Skills](https://github.com/addyosmani/agent-skills/tree/e997ac5b9a74eab332d5e9793bb38a38c8cfdd74).

After delivery, the workflow improver receives the completed revision’s recorded model attempts, held actions and tool outcomes. It can inspect scoped receipts and record a candidate with a concrete next check. Publishing a tool correction requires independent qualification and a fixture that fails on the baseline and passes on the correction. Publication selects the qualified correction for future calls when the baseline is still the default. Review the outcome in **Agent activity** and its receipts in **Activity**.

The launcher starts a capability-token-protected Codex App Server on loopback and checks for a ChatGPT sign-in before each subscription turn. Codex owns the credentials. Each attempt opens a fresh ephemeral thread with its sealed input, model, reasoning effort, and output schema.

The sidebar groups Relay, Activity, Project graph and Tools under **Workspace**. Models and Dictionary are under **Settings**. Each project remembers the tab you selected on each page while the app is open. Relaunching opens the project you last selected. Existing installations without a saved selection reopen the project of your latest message.

- **Activity** lists the most recent 100 events. Select a row to inspect it or choose **Needs attention** to filter the list.
- **Project graph** opens on **Files**. Browse a retained snapshot or use **Relationships** to inspect its connections.
- **Tools** opens on a searchable **Library**. Select a result to prepare its arguments. **Versions**, **Changes** and **Automation** group the available operations.
- **Models** shows the active assignments. Select a role and open **Configuration** to edit its model, provider, reasoning effort and preset scope. Set provider environment variables before launch.
- **Dictionary** searches terms from the project's linked dictionaries as you type. Open the selected definition to read or edit it. **Dictionaries** and **Skills** contain their respective management controls.

To start on a particular page, run `pwsh -File .\Start-RelAI.ps1 -View models`. Accepted views are `relay`, `activity`, `graph`, `tools`, `models`, `dictionary` and `open`.

| Provider | Configuration | Wire protocol |
|---|---|---|
| Codex Pro (default) | ChatGPT sign-in through Codex CLI | Local Codex App Server JSON-RPC with structured turn output |
| Anthropic | `ANTHROPIC_API_KEY`, exact Claude model ID | Anthropic Messages with adaptive thinking and structured output |
| Self-hosted Qwen | `RELAI_QWEN_CHAT_URL` set to the complete chat-completions endpoint, exact served model ID, optional `RELAI_QWEN_KEY` | OpenAI-compatible Chat Completions with JSON Schema and reasoning effort |

Use HTTPS for remote deployments. A local Qwen server can use loopback HTTP. Select a deployment that supports the requested effort, structured output, and attachment media. Text and images have provider-specific representations. Anthropic also supports a PDF document part. The Codex adapter uses the experimental WebSocket interface.

## Project knowledge graph

Open **Knowledge** under **Project graph** or **Dictionary**. Drag the 3D view to rotate it, scroll over it to zoom, and select a node in the graph or in **Browse nodes**. Search and paging keep the selected node visible so you can link it to a node elsewhere in the graph. Use **Verify node**, **Save node content**, and **Save relationship** to review and edit the selected evidence. Source nodes show the file, byte range and digest. Changes to a file produce new source nodes for its new digest.

The graph combines enabled dictionary entries, source specifications, code, and accepted agent findings. Source indexing works locally, discovers Rust and FluxR declarations, and uses file excerpts for other supported code. It processes up to 120 files, 4 MiB and 3,000 source nodes per refresh, and shows partial coverage when it reaches a project scan limit. Inferred links are marked as candidates. You can confirm, add or remove a typed link.

Generated nodes start at trust 10. Verification adds 10 points, an agent correction with a source reference adds 2, a human content edit adds 15 and records human authorship, and a relationship edit adds 5. Human verification applies to the current text. A later agent edit keeps the revision history and requires a fresh check for that status.

RelAI selects matching graph evidence for each model turn, including intake, worker assignments, tool continuations and reviews. Accepted responses update the active request’s graph context. RelAI discards those checkpoint selections when the request closes, stops or changes revision. Unverified agent observations are eligible for recall within their request. A human can verify or edit one to make it eligible for other requests in the same project.

## Tests

```powershell
pwsh -File .\Test-RelAI.ps1
pwsh -File .\Start-RelAI.ps1 -CheckProvider
```

The first command runs checked FluxR cases under `tests/offline` and `tests/transport` against the application bundle. Each case starts with a temporary project and private state. Transport tests use loopback services. Install Git and Python 3 for the reference Git fixture. The second command starts the local Codex service and runs two subscription checks. One verifies an attached word, final delivery and improvement in two model turns. The other resumes an existing upload question in a disposable project. It checks that RelAI routes the reply, reads the project README and returns its unique value within five model turns. Anthropic and Qwen integrations have not been exercised against endpoints.

## Application and runtime

The source under `app/` contains the checked FluxR relay, scheduler, provider adapters, dictionary, tools, and view definitions. The application manifest declares public commands, provider destinations, and permitted continuations. FluxR supplies the portable VM, SQLite, file and Git transactions, document codecs, provider transports and native controls through its application host standard library. The runtime pin is in `fluxr-runtime.json`. The checked desktop modules turn dashboard data into keyed control descriptions and handle edits, navigation, and command results. The reusable FluxR Win32 library creates the native controls, handles Windows messages, and reuses controls across updates. The window and controller run on separate threads. [FluxR native window contract](https://github.com/Ryd-rb/FluxR-lang/blob/main/docs/native-windows-ui.md) User-authored tools execute in a separate bounded portable invocation with no native imports.

Tools use stable dictionary entries. Promoting a qualified version checks the expected current default and its capability. It creates a new binding revision and preserves human-edited wording. A project's owner can review proposed wording changes in **Dictionary**. Changing a definition leaves executable versions under registry control.

Chat executes requested edits, Git changes and connector writes directly and records their receipts. Windows file effects use TxF for supported local volumes. Protected checkout patches currently require a detached HEAD or a loose branch reference. A chat write uses a project’s registered POST connector with its fixed destination and argument schema. RelAI records the exact request before sending and reuses its receipt for a duplicate write in the same request revision. An uncertain write is reported without resending. The typed integration endpoints retain their existing grant contracts. Schedules and monitors can run selected read tools without a model call.

Git staging consumes selected artifact versions. Commits preserve the existing index and include only selected staged paths. A managed linked worktree is a detached checkout under RelAI's private directory on a compatible NTFS volume. Removal checks ownership, contents, index, metadata and reachability, and retains a commit anchor. Git fetch and push each operate on one registered HTTPS repository and branch. Chat pushes use the exact advertised tip and local target commit and reject non-fast-forward updates. RelAI can check an uncertain push by reading the remote branch. The daemon uses an embedded Git implementation. [Git Smart HTTP protocol](https://git-scm.com/docs/gitprotocol-http)

An owner can grant or revoke a live external file for a single request revision and session through **Tools → Changes → File changes → Select or revoke a live source**. Supply `op` (`allow`, `list`, or `revoke`), `request`, `revision`, and `host_path` for a file operation. The optional `session` defaults to the project's discriminator. A queued read rechecks the selection before issuing I/O and before admitting its result. A normal attachment captures the submitted bytes and keeps its original host path private.

A skill package can include `relai-skill.json` with pinned `tool_refs` and `tool_drafts`. Installation retains the source, contract and test files. The user can inspect a draft and explicitly propose it through `skill_draft`. Installed packages can also be pinned to a commit and package directory from an approved fetch. [FluxR application tests](tests/offline)

The pinned FluxR language supports raw multiline UTF-8 text with `@text` and grouped accumulator calls with `@build`. The desktop views use both for control descriptions and queries. The compiler links entry points across source documents. Each entry retains its reachable functions and host signatures. The same interpreter runs the application and the separately bounded authored tools. [FluxR UTF-8 support](https://github.com/Ryd-rb/FluxR-lang/commit/69e1898934f8954f6f03a51bd7bc9ffc1ed3b620) · [FluxR application linker](https://github.com/Ryd-rb/FluxR-lang/commit/62e412b1b7aa34cad1c8472d7f974e0bfc111552)

Use `-ExternalProvider` to launch without starting a Codex service when using only Anthropic or Qwen. For local API integrations, use `-Headless` and optionally `-Port`. Headless mode prints the loopback origin and a per-launch credential for authenticated API calls. Keep the credential and the state directory private.

## Acceptance

[Implementation and test coverage](ACCEPTANCE.md) records the verified behavior and remaining work against the [design](DESIGN.md).
