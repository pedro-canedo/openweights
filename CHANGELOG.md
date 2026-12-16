# Changelog

Every released version of OpenWeights, newest first. Installers live on the
[releases page](https://github.com/pedro-canedo/openweights/releases); the
narrative of the version you would download today is in
[What's new](https://pedro-canedo.github.io/openweights/guide/whats-new).

Release notes for 0.16.0 onwards are written in `docs/releases/<version>.md`,
which is the single source this file, the GitHub release body and the site all
come from. Entries below the marker further down were recovered from the
published releases and the version commits, and are kept as history.

## [0.30.1] — 2026-12-16

- **Fixed: "Download and chat" seemed to do nothing in families with many sizes.** The "Before downloading" panel (size, free space, time and the confirm button) opened at the end of the table; for Qwen4-35B-A3B, with 15 sizes, it was off screen. It now opens right below the size you clicked, scrolls into view and focus moves to **Download**.

## [0.30.0] — 2026-12-15

**Strata: giant models on your PC**

- **A second engine, next to llama.cpp.** [Strata](https://github.com/Niko1221/Strata) (MIT) splits large mixture-of-experts models across the card, RAM and SSD. With it, Qwen3.8-Flash-Next, Qwen4-35B-A3B, Inkling 2 Mini, Ling-3.2 and Hy4-Flash answer on an ordinary PC. It works with NVIDIA, AMD and Intel Arc cards on Windows and Linux, and with Apple Silicon.
- **From Discover to chat with no terminal.** In **Discover → Strata · giants**, each size carries Strata's own verdict for your machine (**Recommended**, **Fits** or **May run slower**, with its warning) and, before downloading, the size, free space and time. **Download and chat** prepares Strata the first time and opens the chat with the model when it ends. You can leave the screen: the end of the download tells you wherever you are. Cancelling keeps what already arrived. The bar shows how much arrived and the speed, and a download stuck for 3 minutes becomes a notice with **Retry** and the log.
- **You pick the engine.** The welcome window asks: **llama.cpp**, for GGUF on any machine, or **Strata**, for the giant MoEs (turned off, with the reason, where there is no card it uses). Strata is prepared right there, and the first suggested model is the size it recommends. A picker at the top of the sidebar and in Settings switches the default engine: the catalog Discover opens and which models come first in the chat.
- **Strata downloads that move on Windows.** The app creates the download's files as sparse. Without that, Windows filled the whole file with zeros before writing the first piece, and the bar sat at 0% for many minutes.
- **The app switches engines on its own.** Picking a `strata:` model in the chat starts Strata and unloads llama.cpp from the card; going back to a GGUF does the opposite. The bubble shows the load with its time and stage. If it fails, a card gives the reason and shows the log.
- **For other programs and agents.** Local Server shows the address, key and model of the running Strata (OpenAI and Anthropic APIs, this machine only, key fixed across model switches). OwCLI and AgenticOw see the model on their own, with the `strata:` prefix.
- **Isolated and always current.** Program, engine and logs live in `strata/` in the app's data folder, and models in `Strata/` in the models folder. Nothing goes into your user folders. The app updates Strata on its own (you can turn that off in **Settings → Strata**), and every update is checked: an Ed25519-signed feed verified with a key built into the app, and the sha256 of each package. A contract test runs twice a week against the newest published version.
- My Models lists Strata models with Chat and Remove. The status bar shows when it is running, and the log panel gains the **Strata** source. A failed download tells you from any screen.

**Engine**

- **llama.cpp b12977 (v1.1.1)**, replacing August's b10441: about 2,500 builds of fixes and new model support, Qwen4 and Inkling 2 among them. On Windows, the CUDA 13 package is now 13.5 and still runs on driver 580 or newer. `cuda-13.3` folders already installed keep working until you download the new engine.
- **The new-engine notice works again.** Since v1.0.0, llama.cpp's "latest release" points at the semver tag (`v1.1.1`), which has no build number, and the notice died silently. It now reads the recent releases and picks the newest build.
- **PrismML fork at `prism-b12303`** (was `prism-b10709`), for the ternary Bonsai models. The sizes shown before downloading were checked: about 30 MB for the Vulkan build, about 587 MB for CUDA 13.3 on Windows and about 792 MB (1.1 GB on disk) for CUDA 12.8 on Linux.
- **New quantizations recognized:** MXFP4 (gpt-oss, Kimi), NVFP4, FP8 (F8_E4M3) and the ternary TQ1_0/TQ2_0, with bits per weight computed from ggml's blocks and the right place in the quality order.
- Speculative decoding: v1.1's `draft-dflash2` and `draft-lilicorr` types join the flag catalog. Profiles already measured keep working.
- Asking for a reasoning level the model's template does not accept now returns **HTTP 400** with the accepted levels (it was 500). Jev already sends only the template's own levels.

**Models**

- First run suggests **Qwen4 35B-A3B** instead of Qwen3.6 35B-A3B, and **Inkling 2 Mini** joins the list.

**OwCLI**

- **Fixed: a new agent tab no longer dies with "local database appears to be damaged".** The databases were not damaged: when a tab opened, the app reread the history right away, and two OwCLI processes opened the same databases at once, which Windows refuses. Now one waits for the other. And if a tab still exits at startup with a database error, the app checks each database on its own: an intact one stays as it is, a truly damaged one is set aside (renamed with `.danificado`, never deleted), and the tab is reopened with the same choices, with a notice saying what was done.
- **Fixed: `owcli exec -c key=value` in the system terminal sent the request to OpenAI.** In 0.28, a `-c` after the `exec` subcommand dropped the OpenWeights provider, and the request, prompt text included, went to OpenAI's API, which refused it for lack of a key. Sessions opened by the app were not affected (the app passes `-c` before the subcommand). On the new base, the same command stays on OpenWeights.
- **Based on Codex CLI `rust-v0.174.0`** (was `0.157.1`): two and a half months of upstream fixes to the agent, the terminal interface and MCP.
- New features that talk to OpenAI or third-party clouds ship turned off: OpenAI access programs and API-key catalog, desktop-app voice and annotation, daemon updates, ultra fast mode and the sign-in wizards for Bedrock, Vertex AI and gateways. Nothing leaves your machine, as before.
- MCP tools still reach the local model as `mcp__server__tool`. Upstream now sends namespaced tools to every provider, and llama.cpp dropped them without a warning; OwCLI keeps flattening the names.

**API**

- The API reference documents `/v1/responses`, `/v1/messages` and `/v1/messages/count_tokens`, which the server already served.

**Platform**

- Tauri 2.13 and Vite 8. CI builds with a pinned Rust version (1.98.1); the minimum supported is 1.92.
- Accessibility: the accessible name of the status bar's models button, of OwCLI's conversation items and of "Download and chat" now contains the visible text (WCAG 2.5.3). Voice-control users find the button by saying what is written on it.

**Left for next time**

- **Local voice, in Portuguese too**, through llama-server's `/tts`; reading aloud uses Deepgram today, English only.
- **A single MCP servers screen** that exports the configuration to OwCLI, AgenticOw and Claude Code.
- **Speculative decoding suggested at download**: the matching drafter alongside the model.
- **A better-protected local API** outside the LAN (trusted hosts), with rerank and embeddings exposed in the app.
- In Strata: **Optimize for this PC** (its calibration, which takes hours) and using a GGUF already on disk with it, without downloading again.
- AgenticOw stays on the `dsh-v0.1.5-rc.3` base. DeepSeek Harness has only published alphas and rcs since, and 0.2.2 changes the required Node (24.22+), the working folder (worktrees) and how files are edited. Syncing is worth it once a stable version ships.
- The decider and MoE engines (third-party forks) stay on September's base.

## [0.28.0] — 2026-10-04

**Fixed**

- **A new OwCLI conversation never opens in your home folder again.** With no folder chosen, the agent opened in your home folder and, with the recommended sandbox (read and edit the folder), could write anywhere in it; continuing a conversation whose folder was gone landed there too. Now a conversation with no project gets a new folder of its own, `~/OwCLI/<date-time-xxxx>`. When continuing, a missing standalone folder is recreated; any other gives a notice with **Try again** and **Delete the conversation**, instead of opening somewhere else. The exception is conversations from before this version that ran in your home folder: continuing one of them opens the agent there again, as before; to leave it, start a new conversation or one in a project. Plain terminals still open in your home folder, and the `owcli` command in the system terminal runs in the folder you are in, like `git`.

**OwCLI**

- **Projects**, as on claude.ai: a name and a folder that group the conversations held in it. The folder can be new (`~/OwCLI/projetos/<name>`) or one that already exists, such as a repository. The sidebar now has **Open**, **Projects** (collapsible, with **+** to open an agent in the project and **⋯** with Rename, Open the folder and Remove from list) and **Conversations**. Removing a project only takes it off the list: no file is deleted. A project whose folder is gone shows dimmed, with a notice.
- The agent dialog swaps the folder for a **Project** field ("None — standalone conversation" is the default, and you can create a project right there). Every opening starts fresh: approval and sandbox no longer leak from the previous time.
- **Delete a conversation** (the ⋯ menu, right click or Delete): it goes away at once and a notice offers **Undo** for 8 seconds. An empty standalone folder goes with it; if the agent left files in it, the app asks first, saying how many and how much space they take. A project's folder is never deleted. If the app closes before the notice goes away, the deletion finishes on the next launch, without deleting a folder that has files; if **Undo** fails, the conversation is never deleted, and the notice offers **Try again**. A conversation open in a tab cannot be deleted. The standalone folder of an agent opened and closed with nothing written also goes away.
- History shows up to 200 conversations (it was 50) and is also reread when a new agent session starts.
- The configuration backup carries OwCLI projects (name and path).

**GPU power**

- **Disable P2 for CUDA (VRAM at stock clock)**, on the GPU power card (Local server › Performance), off by default. While CUDA runs, the NVIDIA driver keeps memory below its stock clock (on an RTX 3090, 9501 MHz instead of 9751), and generating tokens is bound by that bandwidth: the difference is worth about 2–3% tokens per second. The option writes an application profile to the driver, `OpenWeights (llama.cpp)`, with "CUDA - Force P2 State" off for `llama-server.exe` and `llama-bench.exe`; unchecking deletes the profile. It takes effect the next time the server starts, and the card offers **Restart now**. It may ask for administrator. If a driver update resets the profile, the card tells you and offers to apply it again, or to drop the option without writing anything. If the executable was already in a profile of yours, the setting goes there and unchecking gives back the value that was there; if P2 stays off through a profile the app did not write, or through the driver's global profile, the card says so instead of "Restored". The option shows even when the driver does not report the power limit, as on many laptops. Windows only.

## [0.27.2] — 2026-09-29

- **The OwCLI agent recovers when the model is cut off in the middle of a tool call.** On a big task (a whole file written at once), generation could stop in the middle of a call's arguments. The engine hands that call back as if it were complete, the agent keeps it in its history and, from then on, every request got HTTP 500 (`Failed to parse tool call arguments as JSON`): the screen sat on "We're currently experiencing high demand" and even "continue" did nothing. Now the app replaces the cut-off call, in the history, with a notice that keeps the start of what the model wrote; the model sees the call did not run and redoes it in smaller pieces. Reproduced with the real llama-server.
- The logs panel (`Ctrl+Shift+L`) records when this happens.

## [0.27.1] — 2026-09-29

- **OwCLI shows the model's reasoning while it works.** Local models think before they answer, sometimes for minutes, and the screen only said "Working (3m 30s)". Sessions opened by the app now display the reasoning as the model writes it, so you can follow what it is weighing. Tested with Ternary Bonsai 2: the reasoning shows up before the answer.
- The logs panel (`Ctrl+Shift+L`) keeps showing the engine's side, with tokens generated and speed.

## [0.27.0] — 2026-09-29

**Fixed**

- **A model's number of simultaneous conversations now takes effect.** The global `--parallel` went on the server command line, and the command line wins over a model's section in the Router: the value chosen for a model was ignored (measured on llama.cpp b10441). Now, with the Router INI, the global number goes to the `[*]` section and a model that asked for another gets its own.

**Seeing what is running**

- **Logs panel** (`Ctrl+Shift+L`, the status bar button or the palette): llama-server, the decider, 9router, the OwCLI gateway and OpenWeights itself in one place. It filters by source and text, pauses, copies, saves to the app's `exports` folder and clears. What the server said while it started is still there when you open the panel later.
- **The command preview** in Local Server › Performance leaves its collapsed section: it shows the exact command, the environment and the INI, says whether what is running is what is configured (**Pending changes** means a restart will change something), copies as a shell command with the API key masked and opens the INI in its folder.
- **Adjust for this machine** and the concurrency numbers (concurrent models, conversations at once) live in Local Server › Performance, in one place. The button in My Models takes you there with the panel already open.
- Every manual flag in the catalog that differs from the llama.cpp default gets a **Modified** badge and a **↺ Default** that undoes it.

**Errors that say what to do**

- Raw text (`HTTP 500: …`) gives way to a card saying what happened, why and the button that fixes it: install the engine, open Local Server or Sources, start a new conversation, try again. The original text stays collapsed and copyable. It applies in Chat, in the library (which used to fail looking empty), in downloads, on first run, in Local Server and in Sources.
- **Deleting a message** removes it at once and gives five seconds to **Undo**; only then does the app really delete it.
- **Cancelling or discarding a download** asks first and says how many gigabytes are lost. Deleting a model also shows its size.
- **AgenticOw only downloads after your click**, with the size up front (the runtime and, if needed, the portable Node.js).

**Configuration and library**

- **Configuration backup** (Settings): exports server, per-model profiles, presets and provider choices as JSON, and imports on another machine, confirming first and saying what the file brings. Keys and passwords only go if you tick the box.
- **My Models as a table**: sorts by name, source, quantization or size; select several and delete them at once, with the total that returns to disk; open each model's folder.
- **Chat, in Advanced mode**: `min_p`, repeat, presence and frequency penalties, seed, stop sequences, JSON answers (with an optional schema) and **Use the server's defaults**. **Copy request** gives the chat's call as cURL, Python or JavaScript, without the API key.
- **Glossary**: a **?** next to quantization, GGUF, context, VRAM, tok/s, MoE, KV cache and slot explains each term in plain words.

**OwCLI**

- **The `owcli` command in any system terminal** (Settings, opt-in): puts `owcli` on the PATH without touching anything that is not the app's. When the agent updates, the command moves to the new version before the old one is deleted, and a version in use is never deleted.

## [0.26.1] — 2026-09-29

- **OwCLI answers with Ternary Bonsai 2 and Qwen3.8.** With these models the agent showed "We're currently experiencing high demand, which may cause temporary errors" on every message, even with the model loaded and working in chat. It was not demand: the engine refused the request, because the model accepts a single system message, at the start, and the agent sends several. The app now merges them before the request reaches the engine. Tested with Bonsai, on a greeting and on a turn where the agent reads a file.
- **9router models work in OwCLI right after 9router starts.** Before, the "401 Unauthorized: Missing API key" error showed up when 9router had just been installed: its key only exists after its first boot, and the app built the model list before that and never redid it. Now a source without a key is left out, and the app tries again every few seconds until the key shows up.

## [0.26.0] — 2026-09-29

- **Terminal or agent, in every new session.** On the OwCLI screen, the **+**, the empty screen, every empty pane of the grid and the palette (Ctrl+K, "Open the OwCLI agent") offer both ways in: a plain terminal or the **OwCLI agent**, our fork of OpenAI's Codex CLI, which reads, writes and runs code in the folder you choose, thinking only with the app's models.
- **The agent installs the first time you pick it.** It is a separate program of about 100 MB: the app shows the size on the button and only downloads if you accept, checks the package against the size and sha256 it carries, and tries the agent on this machine before keeping it. There are packages for Linux x64, Windows x64 and macOS.
- The agent does not talk to OpenAI or GitHub: telemetry, version checks and OpenAI's features are off, and even `owcli doctor` only tests OpenWeights.
- **Discover says what is happening with each download.** Each file's button follows the actual download — Downloading with the percentage, Resume, Try again with the reason, Chat once the file is in your library — and no longer gets stuck on "Downloading…". A download that does not even start says why.
- When a download finishes, a notice that the model is ready shows up on any screen, with **Chat**; with the window unfocused, a system notification too.
- The version recommended for the machine comes first, with its size on the button (**Download recommended**); the others sit under **Other versions**. Before starting, the app checks the disk space and, if it does not fit, says how much is missing.
- In the results list, a badge flags the clear cases: **Fits the GPU** and **Too big**.

## [0.25.1] — 2026-09-28

- On Linux (AppImage), the app window went blank — and blank again on every reload — when an emoji with a gradient, such as the smiling face or the rocket, showed up on screen. It happened at the end of a chat answer, in the terminal or in a text field. The browser engine bundled in the package was built against one version of FreeType (the library that draws fonts) and uses the system's; on systems with a newer FreeType and the colour emoji in the COLRv1 format, such as Fedora 44, it read the gradient colours from the wrong place and crashed. The app now hides those fonts from its own interface when the versions differ, and emoji show in black and white. Programs the app opens (an editor started from the terminal, for instance) keep the system fonts.
- The first model suggested on first run comes in a light version, 4 to 5 bits per weight, on machines with a graphics card too: on an RTX 3090, Ornith 9B goes from a 17 GB download to about 5.5 GB. The best-quality version is still in Discover.

## [0.25.0] — 2026-09-28

- **Terminals inside the app.** The OwCLI screen opens real shells (bash, zsh, PowerShell), several at once, in a grid of 1, 2 or 4 panes. A session keeps running when you switch screens, an amber dot (and a system notification, with the window unfocused) tells you when a program needs your attention, and Ctrl+Shift+C and Ctrl+Shift+V copy and paste.
- Claude Code, Aider and OpenCode, opened from **Local Server → Use it in another app**, start in a session on that screen, with a real terminal. On Linux and macOS they used to run with no terminal at all. On Windows, **External terminal** is still there.
- **Simple and Advanced mode.** A new install starts in Simple: the sidebar shows Get started (Chat, Discover, My Models) and Agents, and leaves out the Local Server, Sources, Train and the chat's fine-tuning controls. Anyone updating stays in Advanced. The switch lives in **Settings → Preferences**.
- **First run goes all the way to the first conversation**, in three steps: the computer, the engine and the first model. The app suggests three models that fit the machine, with Ornith 9B first, and **Download and chat** opens Chat with the chosen model once the download finishes.
- **Command palette (Ctrl+K)** with every screen, tab and action, plus shortcuts: Ctrl+N new conversation, Ctrl+, Settings, Ctrl+1…9 the screens, ? the full list.
- **Quick model switch:** clicking the model in the status bar lists the Local Server's models, with Load and Unload right there. The chat's model picker marks the ones already in memory, gets a search box and remembers your last choice.
- The **hardware monitor** opens again (the footer was hiding it), keeps 15 minutes of CPU, GPU, VRAM, power, temperature and tokens per second, and can be pinned.
- On Linux with an NVIDIA card, **Bonsai 2 (PQ2_0) runs on the GPU**: the PrismML engine installs its CUDA 12.8 build (~727 MB, one click on the model card). The Vulkan engine ran this format on the CPU, under 1 token per second; on an RTX 3090 it is about 66.
- **Models that fit entirely on the card are faster**: the app left one layer (the output one) on the CPU. On an RTX 3090, Qwen3-Coder-30B went from 139 to 161 tok/s and Bonsai 2 from 23 to 69.
- **Chat answers from local models are saved to the conversation again.** And when the token limit runs out while the model is thinking, the message says so instead of stopping at "Thought for…".
- A profile with MTP speculation on a model without an MTP head (Qwen3-Coder-30B-A3B, for example) no longer stops it from loading: the app loads it without MTP and the screen says so. And Discover no longer offers the separate MTP head or the imatrix as if they were the model.
- Accessibility: readable status colours in the light theme, visible keyboard focus, dialogs and menus that keyboard and screen reader can reach, and **Interface size** in Settings.
- The Train screen in English too, numbers in the interface language's format, searching the engine's flags by what they do and by category, a resizable Discover list and a **Help** item that opens this guide.
- Automatic speculation tuning waits for a long request in progress to finish before restarting the engine.

## [0.24.2] — 2026-09-28

- On Linux (AppImage), AgenticOw's "Choose workspace" opens the folder picker again. System programs launched by the app and by AgenticOw — `zenity`, `python3`, `curl`, `git`, the file manager, the browser — inherited the libraries bundled in the package and died with "symbol lookup error"; they now get the system environment, and the agent's tools can run Python and curl in the workspace again.
- For the same reason, on Linux external links, "Open on Hugging Face" and the Hugging Face login opened nothing, with no error shown. They now open in the default browser.
- The app's own folder picker on Linux also works without the file portal (i3, sway), through the system's zenity.
- In the chat, High, Extra and Max returned HTTP 500 ("Unexpected reasoning effort high") on models that only accept their own reasoning levels, such as Qwen3.8 and Ternary Bonsai 2. The app now translates the effort into the level the model declares — `xhigh` on those two —, including when Jev picks the effort.
- With an image in the message, Jev recognises the model again and decides the effort, instead of skipping the decision.

## [0.24.1] — 2026-09-23

- AgenticOw no longer asks for a DeepSeek key when it opens. It has no provider of its own: the native DeepSeek provider and its web search are out of the build, and models come only from OpenWeights' sources — the Local Server, OpenRouter and 9router.
- Running with no model at all, the AgenticOw screen shows those three sources instead of an empty interface, with what each has right now and the next step. With a model in the library, the Local Server starts right there; the rest opens the matching tab in Sources. The interface comes back as soon as the first model arrives.
- AgenticOw's default model is now the app's first model — local, else OpenRouter, else 9router — including for anyone who brought over from the DeepSeek Harness a default pointing at DeepSeek.
- AgenticOw's Models page says models come from OpenWeights and no longer offers "Add provider", which the app's list would replace.
- The `web_search` tool tells the model search is unavailable; `web_fetch` still reads the pages it is given.

## [0.24.0] — 2026-09-23

- The coding agent is now AgenticOw, OpenWeights' fork of the DeepSeek Harness (MIT), kept at `pedro-canedo/agenticow`. Its runtime is built by our CI for Windows, Linux and macOS and pinned by each app version, so the agent updates together with OpenWeights — the DeepSeek Harness from npm was stuck on an old version, because the newer ones crash while starting in the mode the app uses.
- The first open downloads one prebuilt package (33 to 43 MB depending on the system), checked against the sha256 and size built into the app binary, instead of resolving about 190 npm packages for ten to thirty minutes. After that it opens in seconds. The previous runtime version is only deleted once the new one has started successfully.
- The interface shows inside the main window, no longer in a separate panel or window: switching screens does not reload the session, and the app's dialogs stay on top of it.
- Portuguese and English interface, following the app language without a restart.
- Local Server models, OpenRouter favourites and 9router arrive through a channel of their own and stay current while the agent runs — starting or stopping the engine, downloading or deleting a model, changing Jev, the OpenRouter key or favourites, or 9router updates the model picker without a restart. API keys live only in the process memory.
- With no local server and no provider on, the AgenticOw bar says there are no OpenWeights models and links to the Local Server; the notice goes away once the engine starts.
- Session telemetry, message and command feedback, and the plugin inventory sent to DeepSeek's API are switched off.
- On the first open, DeepSeek Harness sessions and settings are copied into AgenticOw; the original folder is left untouched, and going back to an earlier version finds everything. The old DeepSeek Harness install (`providers/dsh`, in the app data folder) is not deleted and can be removed by hand.

## [0.23.1] — 2026-09-23

- On Linux, engine setup stopped at "llama-server not found inside llama-…-bin-win-cpu-x64.zip": the app downloaded the llama.cpp package built for Windows. It now downloads the Linux one — Vulkan when there is a graphics card, CPU when there is not.
- GPUs are now detected on Linux — NVIDIA through the driver (NVML), AMD and Intel through what the kernel reports — and the welcome screen no longer says "No dedicated GPU" on machines that have one. The hardware monitor shows usage, VRAM, temperature and power draw.
- NVIDIA cards on Linux run the official engine through Vulkan: the llama.cpp version the app uses does not publish CUDA builds for Linux.
- The power limit of NVIDIA cards now shows on Linux too; applying a new one asks for the system password.
- The one-line installer gives the AppImage shortcut the app icon, and the open window is tied to it in the dock instead of showing the generic gear.

## [0.23.0] — 2026-09-22

- The Jev decision layer no longer depends on the OpenRouter API. A local decider — a second `llama-server` built from the parallel-decision fork of llama.cpp, with a small model dedicated to deciding (Qwen2.5-1.5B-Instruct by default) — answers how much reasoning each message needs in milliseconds, without the message leaving the machine.
- One-click install from the new Decisions tab in Model sources: the engine (built and published by OpenWeights itself) and the model show up in the downloads panel, and the decider starts and stops together with the local server. Any GGUF in the library can be picked as the decider.
- Jev on OpenRouter becomes the fallback, used only when the local decider is not installed, is still loading, or fails; the fallback can be switched off. The chat and the `x-openweights-jev` header say which decider answered.
- The local proxy on `127.0.0.1:11712` forwards `POST /v1/decision` to the local decider, so coding agents, the gateway and the decision playground can ask their own structured questions.
- The decider holds about 2.6 GB of VRAM while it runs: it switches itself on only on GPUs with 12 GB or more; below that the screen shows the cost and lets you turn it on by hand. Windows and Linux with an NVIDIA GPU on CUDA 13.

## [0.22.3] — 2026-09-22

- The DeepSeek Harness panel window used to rebuild the address from the port. It now opens the whole address the harness itself prints on startup, and the readiness check queries that same address.
- This prepares the app for the next harness releases, which announce the address with a session credential and refuse the page without it. The harness version the app installs is unchanged: the one published after it does not finish starting up in our tests.

## [0.22.2] — 2026-09-21

- Optimizing or tuning a Bonsai model ended in "the comparison was not completed". Every measurement runs a llama.cpp binary against the file, and the app always reached for the official one, which cannot open these files.
- Each measurement now uses the engine that can open the model: the PrismML one for a Bonsai, the official one for everything else. This covers optimization, comparison, the sweep, "Measure now" and the background auto-tune.
- The MoE-cache arm is skipped for Bonsai models, because it is a different fork that also cannot open these files.
- When the required engine is not installed, the screen explains it and points to the install button instead of showing an error code.

## [0.22.1] — 2026-09-21

- Installing the PrismML engine failed on Windows with "Access denied (os error 5)": the execution check ran in the temporary folder and the folder move came right after, while the just-run executable still held it. The folder is now moved first and the check runs in place.
- Moving a freshly extracted engine folder now retries with a pause, as removal already did, because antivirus software briefly holds new files.

## [0.22.0] — 2026-09-20

- PrismML's Ternary Bonsai 2 models (PTQ1_0, PQ2_0) now run: the app reads the tensor types from the GGUF header, knows which files need PrismML's fork of llama.cpp, and installs that engine together with the download, in one click.
- The engine switches on demand: picking a Bonsai model restarts the local server on the PrismML engine; picking another model restarts it on the official build. The Local Server header says which one is running.
- A Bonsai model without the engine (imported by hand or a failed install) shows an "Install PrismML engine" button in the chat and in the library instead of an error; the quantization drawer warns before the download.
- The PQ2_0, PTQ1_0, Q2_0 and Q1_0 labels get a name, bits per weight and a ranking position instead of "?".
- Deleting a model while the server is running unloads it at once and restarts the server when idle, instead of leaving a ghost entry that answered HTTP 500.

## [0.21.0] — 2026-09-19

- Jev (TypeSafe's decision model, through the OpenRouter key) decides per message whether the local model should think and how hard — none, medium or high — instead of the conversation's fixed effort. Run details show the decision and its confidence.
- A local proxy on port 11712 applies the same decision to requests from the DeepSeek Harness and the other agents the app launches. Streaming and every other request pass through untouched; without a decision, the request goes as the agent sent it.
- New card in Sources → OpenRouter, off by default and available only once the key is set: switches for chat and agents, a confidence floor, a test decision, session counters and a notice of what leaves the machine.
- Only levels the model's chat template accepts are written; models without reasoning never trigger a call.

## [0.20.0-rc.1] — 2026-09-12

- **Train** opens the optional Studio: data, training and results inside the desktop interface.
- A single book can produce separate training, validation and test partitions. Conversations preserve real messages; prose is never converted into fabricated question/answer pairs.
- Private Windows runtime with Python, PyTorch/CUDA, QLoRA and GGUF tools; on-demand installation with signed catalogs and SHA-256 verification.
- Optional local Tesseract OCR with Portuguese and English. Mixed PDFs reuse native text and preparation resumes from completed pages.
- Initial Qwen3-0.6B recipe with benchmark, short training, evaluation and automatic Q4_K_M export. The model is published into the library and can be opened in chat.
- Explicit engine stop before training, GPU exclusion, cooperative cancellation, verified checkpoints and copy-based import from the MVP.

**Release candidate:** training and export were exercised on Windows with an RTX 3090. A short experiment does not guarantee factual answers about documents. OCR was tested on a rasterized book sample and a mixed PDF, not every kind of scan. Training targets Windows x64 with NVIDIA; chat remains available on existing platforms. This candidate does not automatically replace the stable version through the updater.

## [0.20.5] — 2026-09-18

- 9router now checks the version published on npm and offers an Update button in Sources, without opening a console.
- Updates preserve accounts and settings, prepare the package before replacing it and restart 9router if it was already running. Requests in progress may be interrupted during the restart.
- The displayed version comes from the installed package. Version comparison prevents downgrades, and preparation failures leave the previous installation intact.
- The installer reads both npm output streams concurrently and applies its timeout to the entire operation, preventing installation stalls.
- Sources also provides the local engine update controls and explains that OpenRouter is updated as an online service.

## [0.20.4] — 2026-09-14

- The Studio home screen now uses project cards showing the base model, source files and next step.
- Run history distinguishes preparation, training and comparison, with dates, run identifiers and the model used when available.
- Search by project, model or stage and filter for ready models, active runs or runs needing attention.
- Ready models can be opened directly in chat from history; the standalone interface offers a GGUF download instead.
- The module-management and MVP-import section was removed from this screen. Existing data is preserved.
- Navigation returns to Studio and saves the current project before starting another. The layout supports narrow windows and light and dark themes.

## [0.20.3] — 2026-09-14

- Studio now keeps sources, datasets, runs and model lineage together in persistent projects.
- The model picker includes Qwen3 0.6B and Qwen3 1.7B, shows estimated resources and accepts Hugging Face bases or local safetensors folders.
- Quick and recommended recipes, an Advanced panel, VRAM/RAM/disk preflight and base-versus-trained comparison are now part of the guided flow.
- Packaged installation now loads the Studio Python backend and UI from the Tauri private runtime, without depending on the development checkout.
- Studio documentation now covers projects, base selection, safe imports and result comparison.

## [0.20.2] — 2026-09-12

- Fixes the reproduced “Access denied (os error 5)” when installing Studio: the download file now allows resizing and resuming writes on Windows.
- Preserves downloaded parts when resuming and restores atomic replacement of the activation marker.
- Version 0.20.1 did not fix this download failure. Update and retry installation; no data deletion or administrator privileges are required.
- Native Windows validation: six tests passed, including fresh download, resume, restart and reinstall. The optional full-package test was not run in this round.

## [0.20.1] — 2026-09-12

- Fixes Training Studio installation and repair on Windows when the runtime marker already exists.
- Activation now tolerates short antivirus locks and explains the next step when permissions remain insufficient.
- Expands the Studio documentation with the training flow, OCR, resume behavior, and troubleshooting.

## [0.20.0] — 2026-09-12

- **Version 0.20.0 without a prerelease suffix**, with rebuilt installers and signed metadata for the application's updater.
- **Train** integrates the optional Studio: book, conversation and code preparation, private Python/CUDA runtime, benchmark, QLoRA and GGUF Q4_K_M export into chat.
- **Optional local OCR** in Portuguese and English with Tesseract and Poppler. Mixed PDFs reuse native text and resume completed pages.
- Cooperative cancellation, verified checkpoints, explicit engine stop and copy-based import from the MVP.

Training initially targets Windows x64 with NVIDIA and was exercised on an RTX 3090. Short training is an experiment and does not guarantee factual answers about documents. The optional training and OCR packages are the same verified packages from 0.20.0-rc.1; this release updates the desktop version and its distribution through the updater.

## [0.19.3] — 2026-09-09

- **Settings, Sources, DeepSeek Harness and My Models now have a clearer visual hierarchy.** Contextual headings, stronger primary actions and easier-to-scan status cards make each screen faster to understand.
- **My Models now includes search, library counts and more room for model names.** File size and local availability are visible before starting a conversation.
- **Model sources explain what each option is for.** llama.cpp, 9router and OpenRouter cards act as direct shortcuts to their controls.
- **The Harness has a clearer entry point for installing, starting, updating and understanding its controlled environment.**
- **Light theme, language switching and narrow screens were reviewed**, with visible focus, Portuguese and English translations and keyboard-accessible actions.

The OpenAI-compatible API, local model references and generation behavior remain unchanged.

## [0.19.2] — 2026-09-08

- **A hand-made adjustment after a measurement is no longer overwritten
  silently.** When the screen gained the choice of which configuration to use,
  the check protecting a manual profile went out along with the one that got in
  the way of switching between options. The two situations are now told apart:
  switching between measured options stays free, and a hand-edited profile is
  flagged on screen before the click.
- **Accepting a flag recommendation no longer sends you back to the official
  engine.** The tuning advisor has no opinion about which engine to use, and
  that silence was being read as "use the official one" — anyone on the
  optional engine was moved back without being asked or told.
- **If applying fails, the previous configuration comes back whole.** One path
  aborted before restoring the profile when reverting the engine failed,
  leaving the new configuration saved with the engine stopped.

Nada precisa ser refeito. As medições guardadas continuam válidas.

## [0.19.1] — 2026-09-08

- **Optimization reported a generation speed that was too high** on machines
  with speculative decoding enabled. The test's long prompt was the same
  paragraph repeated dozens of times, and n-gram speculation found the
  continuation inside the prompt itself: the rate multiplied and the number
  described the test text rather than the model. In a real case the screen
  said 129 tok/s where chat delivered 31.
- The long prompt now varies its tasks and function shapes, and the workload
  identifier moved to `v3` — a measurement taken before this version is not
  comparable with one taken now.

If you have earlier measurements, run the optimization again: the new numbers
will be lower and closer to what a conversation actually delivers. The
comparison between options stays valid, since all of them were measured the
same way.

## [0.19.0] — 2026-09-08

- **Choose any completed optimization option.** Each configuration shows
  generation speed, prompt reading speed and total response time. Recommendations
  still consider total time and stability, but you can now select an alternative
  with faster generation and click **Use configuration**, even without a
  recommended winner. Measurement preserves your current profile until that click.
- **History works while the server is running and idle.** Complete saved
  profiles have an explicit action to apply them and load the model. Older
  measurements without a complete profile are identified; the displayed power
  limit belongs to the measurement and is not changed when reapplying a profile.
- **The performance tab has been reorganized.** Cards with icons, separate
  metrics, an active configuration indicator and a responsive layout highlight
  optimization and history. Manual settings and presets live in an expandable section.
- **Applying keeps controls in sync.** The editor and history refresh after a
  successful application. The choice uses the engine associated with the profile;
  active work prevents application, and loading failures trigger recovery of the
  previous configuration.

Displayed speeds describe the measured workload, not every conversation. This
version does not automatically change settings when optimization finishes:
select an option and confirm with **Use configuration**.

## [0.18.4] — 2026-09-08

- **Downloading a model no longer freezes the computer.** Since 0.18.2 the
  downloader uses several parallel connections, and on Windows that exposed an
  expensive NTFS detail: writing far into a freshly created file makes the
  system physically zero everything before it. With eight connections starting
  at once, that meant gigabytes of pointless writing — the app stopped
  responding, the pause button did nothing, and other applications froze too,
  because the disk belongs to the whole system. Marking the file sparse took
  the same write from 9.54 s to 0.51 ms.
- **The status bar fits on one line at any resolution.** The written labels
  ("ENERGIA", "DISCO") took more room than the numbers themselves and pushed
  the bar onto a second line on smaller screens. Each meter now has a
  pictogram, with the name on hover.

- **The performance history says which model the series belongs to**, and each
  row becomes a button that returns to that configuration. Older measurements
  stay as text: they stored the configuration's label, not the configuration
  itself, and applying an approximation would be worse than offering no button.
- **An inconclusive optimization no longer offers "restore".** When the run
  concludes your current configuration is already the best, nothing was
  applied — yet the screen offered to undo a change that never happened. The
  previous run's verdict also stops showing next to a new run's progress.

Anyone who saw the freeze disappear on its own was not imagining it: the
zeroing happens once per file, on the first distant write, and then it is over.
Downloads already in progress do not need restarting.

## [0.18.3] — 2026-09-08

- **"Discover" works again after the Hub session expires.** A Hugging Face
  login lasts hours; search, the README and the quantization list used the
  token from when the window opened and never refreshed it. Once it expired,
  the Hub answered 401 and the screen became "Something went wrong" — a public
  catalogue hidden behind a stale session. All three now refresh the session
  before asking, and search additionally retries without the token if it is
  refused: the model list is public and does not depend on being signed in.
- **The error card now says what went wrong.** "Something went wrong" with no
  reason never reaches anyone who could fix it. There is now a technical
  details section with the real message.

Nothing needs redoing: anyone with an expired session sees the list again on
opening this version. Signing in to Hugging Face is still only needed to
download models behind an accepted licence.

## [0.18.2] — 2026-09-08

- **Models kept in a subfolder are visible again.** Large Hugging Face
  repositories put each quantization in its own folder (`UD-Q2_K_XL/`), the
  downloader preserved that path, and the library stopped one level short. The
  model sat on disk, complete and invisible. Nothing needs downloading again:
  open **My Models** and it is there.
- **Downloads now use the whole connection.** Shards of the same model download
  together, and each large file is split into ranges with one connection each,
  over HTTP/1.1 — on HTTP/2 the ranges would share a single pipe again.
  Measured end to end, the same file went from 41.9 s to 21.9 s, peaking at
  51.5 MB/s.
- **The desktop shortcut is back on Windows.** It was only created on a fresh
  install, so anyone who installed once and has updated ever since never got
  one and had to find the app in the Start menu. Updating to this version
  creates it. Anyone who deleted theirs on purpose still won't get one.
- Interrupted downloads still resume where they stopped, now range by range. A
  `.part` from an earlier version resumes in the old format rather than
  starting over.

The gain depends on the distance to the server: anyone already saturating their
line with a single connection will see little change. Files under 16 MB keep
using one connection, because splitting small ones costs more than it returns.

## [0.18.0] — 2026-09-08

- **Optimize for my computer**, under My Models → Tune and Local Server →
  Performance. The app installs the optional engine when compatible, then
  measures the current profile, two thread counts and — for models with routed
  experts — the engine with a GPU expert cache at 16, 32 and 64 slots. Warmup
  discarded, three repetitions, short and long prompts, median with range,
  observed memory. Nothing is applied automatically.
- The official engine remains the default. The optional one is a pinned
  revision, verified by SHA256 against the release and by running the binary
  before use; with no published package the app stays on the official engine
  and says so.
- Gated model access: sign in to Hugging Face through the browser, with no
  token to paste. Users who already accepted a licence stop seeing the gate
  warning, and a missing token, a revoked token and an unaccepted licence each
  get their own message and action.
- No icon in the app is a text character any more. The thirty glyphs standing
  in for icons (`✓ × ▾ ▸ ♥ ↓ ↑ ↗ ⚠ ⧉ → • ⭐`) became line pictograms with a
  single stroke weight that no longer depends on the fonts the system has.
- Browsable version history on the site, a troubleshooting page, and reference
  pages for the local API and for llama.cpp configuration.
- Release notes are now written once: the GitHub release, the tag message and
  the CHANGELOG all come from the same file.

Optimization reserves the engine for a few minutes and the local API is
unavailable during that time; avoid external clients and other GPU workloads.
Manual profiles are preserved: applying stores the measured profile and
"restore" brings the previous one back. The optional engine requires Windows or
Linux x86-64 with CUDA; elsewhere the button measures official-engine
configurations only.

## [0.17.0] — 2026-09-07

- Smoother chat with virtualized history, 50 ms streaming updates and deferred
  syntax highlighting. Cancellation preserves partial responses.
- Explicit waiting phases, first-token/first-answer timings and persistent
  run metrics. Missing engine metrics are shown as unavailable.
- Capacity-aware local scheduling, bounded retries and lower-priority title
  generation. Remote providers remain independent of the local queue.
- **Test a better configuration** under Local Server → Performance: warmup,
  three runs per configuration, median/range, apply and restore. Context,
  quantization and reasoning effort are preserved.

The synthetic development fixture reduced median React render CPU by 91.0%
with 500 history messages. This does not claim faster inference. A confirmation
with nine inference samples per client on Windows met the 5% median
non-regression threshold; first-token jitter remains documented.
The comparator requires an idle server and temporarily stops the local API;
avoid external clients and other GPU workloads while testing.

## [0.16.1] — 2026-09-06

### Fix — please update if you are on 0.16.0

The engine card in 0.16.0 said **"the engine is installed but won't run"** on
every machine, even while llama.cpp was serving a model. Nothing was wrong with
the engine: the check read the wrong number.

`llama-server --version` prints
`version: 0.1.0-dev (build 10441, commit 0177dcc73)` — and the check read the
first number after `version:`, which is the zero in `0.1.0-dev`. Since the
folder is named `b10441` and the binary "answered" build 0, the verdict was a
mismatch between folder and contents. The build number now comes from `build`,
where it always was, and the test that should have caught this uses the
binary's real output instead of a format that was assumed.

Everything else in [0.16.0](https://github.com/pedro-canedo/openweights/releases/tag/v0.16.0)
is unchanged.

## [0.16.0] — 2026-09-06

**The configuration screens stopped being piles of cards.** Local Server now
has a pinned status bar — running or stopped, the address with a copy button,
the loaded model and generation speed — and four tabs organised by the question
you arrive with: Overview, Performance, Network, Advanced. On a fresh install,
Overview opens with three numbered steps that disappear once the server answers
its first request. Settings and Sources were reordered by what matters, and the
OpenRouter catalogue finally says how many models you have pinned (only pinned
ones reach the chat picker).

**The AI engine is now verified, not assumed.** The old card read "b10441 ·
cuda13 · installed" from the tag the app *would* install plus the presence of a
file — a CUDA package missing its cudart DLLs passes that check and fails on the
first model load, and anyone with an old build read the new version number and
concluded they were up to date. The app now runs `llama-server --version`,
reads the build the binary reports, and tells you which of five situations you
are in, each with its own fix. It checks on its own shortly after startup and
marks the Settings item in the sidebar when something needs attention. Old
builds left on disk are listed with their size and a button to reclaim the
space.

**The harness reports the version that is actually installed** (read from the
package's own `package.json`) and compares it with the one this release ships —
a mismatch becomes "update pending", with the button that resolves it.

**Model cards render as text again.** Hugging Face READMEs are Markdown mixed
with HTML; the app used to show that HTML literally. It is now translated to
plain Markdown — links, images, tables and code blocks included — before it
reaches the screen.

**The brand in the app is the same geometry as the icons**, generated from a
single source instead of being redrawn by hand in two places.

<!-- gerado-ate-aqui: acima desta linha o conteúdo vem de docs/releases/;
     abaixo é histórico recuperado, escrito à mão, que o gerador preserva -->

## [0.15.2] — 2026-08-31

The Coder answers again, and the Windows installer leaves a desktop shortcut.

## [0.15.1] — 2026-08-31

The model listings show the Hub author's picture, in Discover and in My Models.

## [0.15.0] — 2026-08-31

### Reasoning effort becomes what the model actually accepts — and the status bar starts reporting

Three things the app knew and never showed, and one it offered wrong.

**The reasoning effort was undersized.** The harness got two levels, off and
on — and "on" landed on `xhigh`, the most expensive one there is. That is what
blew the output budget on an open-ended request: the model spent the whole
allowance thinking and stopped before writing its first file.

The chat template inside the GGUF states which levels it accepts, and refuses
anything else with an exception the server returns as a 500. The app now reads
that line and declares exactly those names. Measured against the real server,
same question: `low` produces 583 characters of reasoning, `xhigh` produces
5,742 — ten times more. A template without that validation keeps the plain
on/off switch instead of being handed invented names.

**The status bar reports live.** Which model is up, how much of the window is
already used, and how fast it is answering right now. Context comes from
`/slots`, which belongs to the server rather than to a model — asking does not
wake a sleeping one. Speed comes from the difference of the cumulative decoded
token counter between two reads, because llama.cpp's rate gauges reset on every
scrape and two readers would spoil each other. Since the source is the server,
the number counts the harness and any external app, not just the chat here.

**Watts join the arithmetic.** The bar shows draw and limit next to the GPU,
and a new card switches between the card's stock limit and an efficient target
— both from the driver, neither invented. Generating tokens is bound by memory
bandwidth, not by how much the card may burn, so lowering the limit usually
costs almost nothing in speed. *Usually* is the word: the card tells you to
measure rather than repeating the claim, and for that the performance history
now records the limit in force on every run. Without that column, measuring the
same configuration at 370 W and at 250 W produced two identical rows, and the
delta credited the configuration with a difference that came from watts.

Two honesties the cards state rather than hide: applying the limit needs
administrator rights, and it does not survive a reboot — that is NVIDIA's
design, and no application works around it.

## [0.14.0] — 2026-08-31

A big model fits a small card, and the app says where the ceiling is.

## [0.13.0] — 2026-08-31

### Discovery becomes a list and a panel — and answers before you download

The Discover screen stacked full-width cards with six statistics each: seven
results per screen, comparing two meant scrolling, and the only way to see the
quantizations was a drawer that covered the list — closing it lost your place.
Worse, finding out what a model *is* meant leaving the app for the Hub.

Now it is two columns. The narrow list is for choosing: name, author, size,
when it changed, and what the model can do. The panel on the right is for
deciding, and it answers the questions in the order they come up: **does it fit
my machine** (the quantizations with their hardware verdict, the recommended
one highlighted, a download button on every row), **what is this** (parameters,
architecture, context, licence, capabilities) and **what does the author say**
(the repository's README, rendered right here). The first row comes selected.

Capabilities — vision, tools, reasoning — do not come from the model's name,
which is wrong in both directions. Vision is the `pipeline_tag` its own author
chose; tools and reasoning come from the chat template llama.cpp executes: if
the branch is there, the capability is real. It is the same `enable_thinking`
marker the app already looks for in a downloaded GGUF to offer the harness its
reasoning switch.

The README arrives through a command rather than a fetch from the interface, so
it reuses the Hub token the app already holds — without it, a repository whose
licence you must accept answers 401 and the screen would claim "no description"
for a model that has one. The card's YAML header is stripped, and embedded HTML
is not rendered: model cards carry other people's `<div>`s and images, and a
desktop app has no business executing a stranger's markup.

## [0.12.0] — 2026-08-30

### Thinking gets a switch, output gets a cap, and the sidebar folds away

An open-ended request to the harness — *"let's build a beautiful site with
three.js effects"* — came back cut off, with **Output token limit reached** and
not a single file written. The session record tells the rest: 32,768 output
tokens (the cap the harness assumes when nobody declares one), of which 66,000
*characters* were reasoning and 331 were text. The model wrote the whole site
inside its own thinking — `import * as THREE` appears four times in one block —
and ran out of budget before calling its first tool.

None of that was a context problem. What was missing were two things the app
knows about your models and never told the harness.

- **A reasoning switch.** When a model's chat template reads `enable_thinking`
  (Qwen3 and friends), the route now declares the effort levels and the wire
  format, and the harness shows an effort selector whose **Off** really turns
  thinking off. Detection reads the template inside the GGUF rather than
  guessing from the model's name — the template is what llama.cpp executes, so
  if it reads the variable, the button works. Measured against a real server:
  the same question answers in 2 tokens with thinking off, 30 with it on. The
  route default stays high, because gaining a button must not change how the
  model behaves for someone who never touched it.
- **A declared output cap.** Each local model now declares `maxTokens` — half
  its own context window, between 2k and 64k — instead of the harness assuming
  32k for every model, a promise a 4k-context model cannot keep. Remote routes
  (OpenRouter, 9router) keep the harness defaults: their cap belongs to the
  provider, and asking for more than it accepts is a 400 mid-conversation.
- **A sidebar that folds.** One click turns it into a 56px column of icons,
  giving ~180px back to the stage — which matters now that the harness runs
  embedded, a whole application inside our frame. The choice survives restarts.

## [0.11.0] — 2026-08-30

### The harness gets a screen of its own — and finally installs

The DeepSeek Harness never opened: the button said *Loading…* forever and
nothing was ever installed. This release fixes that and gives the harness the
place it deserves in the app.

- **The install actually finishes.** `npm` writes its whole progress log to
  stderr, and the app was reading stdout only. The other pipe filled up (64 KB
  on Windows), npm blocked on a write, and the app waited for an EOF that could
  never arrive — with the ~190 packages of the dsh monorepo, every single time.
  Both pipes are drained now, so the install runs to the end and its log
  reaches the screen while it does.
- **A DeepSeek Harness item in the sidebar**, right below Chat. Install, start,
  stop and uninstall live there, with the real state of the install, a live log
  and a timer — and once it is up, the harness runs **embedded in the app**,
  not in a separate window. The window is still one button away.
- **You can uninstall it from the app**, and choose whether to also delete the
  sessions and credentials created inside the harness.
- **Honest waiting.** Resolving the dsh dependency tree takes minutes and gigabytes;
  the app now gives npm a large heap, allows up to 45 minutes, and says so on
  screen instead of pretending it is about to finish. You can leave the screen —
  the install keeps going.
- **It opens without a local server too.** If llama.cpp is not up, the harness
  still starts with your remote providers instead of failing the whole launch.
- The **Agent** button in the chat composer and the DeepSeek Harness card in
  Local Server now take you to that screen rather than starting minutes of work
  behind a small button.

## [0.10.0] — 2026-08-30

### The agent moves out — and takes the keys to every provider

**Breaking change**: the built-in agent mode (agent loop, Code Mode, automations, MCP, memory, RAG, Activity) has been discontinued and removed. OpenWeights now focuses on being the best local provider a harness can point at — and opens the harness for you.

- **DeepSeek Harness, one click from the chat.** The Agent button installs dsh into an isolated folder (portable Node, pinned package, nothing touches your system), starts its web mode and opens the panel in an app window. No terminal, no configuration.
- **Every model, every provider.** The app writes your whole catalogue into dsh's settings: local llama.cpp models (with each profile's context window), your OpenRouter favourites and the 9router catalogue — keys travel by environment variable, never in a file.
- **Surgical config writes.** dsh's settings file also holds the choices you make in its own UI; OpenWeights follows dsh's own lock protocol and touches only the provider section.
- Simple chat stays (streaming, markdown, @file, history), and everything else — Local Server with API key/serving stats/benchmarks, Discover, providers, cluster — is untouched.

If you rely on the old built-in agent, stay on v0.9.0.

## [0.9.0] — 2026-08-29

### The server counts what it serves — and speaks Claude

- **Serving stats.** A new card shows total tokens processed, tokens reused from the KV cache, cache efficiency and average prompt/generation speeds — for **all** traffic the server handles, external apps included, straight from the engine's own counters. Session and all-time views (persisted across restarts), per-model filter, one-click clear.
- **The Claude door.** The bundled llama.cpp serves Anthropic's Messages API natively; the Connect card now shows the Claude API URL next to the OpenAI one, with a ready environment block — and **Claude Code** joins the one-click harness list, every tier pointed at your local model.
- **Addresses that work from where you are.** With LAN access on, the Connect card lists your machine's real addresses (WSL and containers can't reach the Windows `127.0.0.1`); with it off, it tells you why.
- Plus: prompt tok/s column in the benchmark history, and the chat now reads the cache fields the server always sent.

## [0.8.0] — 2026-08-29

### The local server becomes a real provider

Point any OpenAI-compatible tool at OpenWeights — one click, no guesswork.

- **API key, end to end.** Generate a `sk-local-…` key in one click. The new **Connect** card hands you everything an external app asks for: base URL (`/v1`), key, loaded model id, plus a copy-paste environment block. A **Test connection** button tells the truth (401 means the running server still has the old key — restart applies it). The key travels via environment variable, never argv, and the internal chat keeps working with auth on.
- **Everything enumerable is now a button or a dropdown.** Port presets (11711, 8080, 1234 and 11434 — apps configured for LM Studio or Ollama connect without changing a thing), selects for concurrent models and parallel requests, chips for LAN, batch/ubatch and speculation settings. Legacy values are never silently overwritten.
- **Benchmark history, per GPU.** Measurements the tuner already recorded now reach the screen: a history card shows the series for your current machine (GPU + driver keyed), with **Δ% vs the previous comparable run** — refusing to compare across engine builds or thermally-suspect runs. Rows record the GPU name and the readable config pairs (`ngl=99 · ctx=16k`), and the chat's real-usage tokens/s shows up aggregated per configuration.

## [0.7.0] — 2026-08-23

Every llama.cpp switch becomes interface: the full flag catalogue moves out of the chat and into Local Server.

## [0.6.1] — 2026-08-21

"Good morning" stops turning into a work plan.

## [0.6.0] — 2026-08-21

The app tunes itself on any machine.

## [0.5.1] — 2026-08-21

The official llama.cpp package already shipped RPC — the overlay build is gone.

## [0.5.0] — 2026-08-20

The other PC's card joins the arithmetic.

## [0.4.1] — 2026-08-20

The agent loop stops giving up on a long spec.

## [0.4.0] — 2026-08-20

The harness stops taking the model's word for it.

## [0.3.0] — 2026-08-19

Session terminal: command output in real time.

## [0.2.1] — 2026-08-19

Primeira versão deste ciclo com instaladores de verdade: a `v0.2.0` foi
publicada sem binário nenhum (o rascunho com os arquivos se perdeu), e este
release a substitui.

**Code Mode** — o modelo escreve um programa que usa as ferramentas de uma vez,
em vez de pedir uma por passo. Medido nesta máquina: 3,4× mais rápido e 7,4×
menos idas ao modelo. O programa roda isolado, e toda chamada continua passando
pela política, pela confirmação e pelo checkpoint.

**Fontes de modelo** — tela própria para provedores externos: OpenRouter com
catálogo público (preço, contexto, suporte a ferramentas) e o 9router
instalado, supervisionado e removido pelo app numa pasta isolada, com painel em
janela própria. Os modelos e combos que ele publica aparecem no seletor do chat.

**Ponto de entrada único (opcional)** — um Traefik local que encaminha um
endereço só para o motor local e para o 9router, por prefixo. Não é túnel: nada
fica alcançável pela internet.

**Code Mode no macOS e no Windows** — o programa roda sob o modo de permissões
do Node, e o caminho entregue a ele precisava de normalização por sistema: no
macOS o link de `/var` derrubava o programa antes da primeira linha; no
Windows, o prefixo verbatim do caminho canônico fazia o mesmo. Nas duas
plataformas o Code Mode não subia.

**Correção de layout** — a interface inteira rolava quando uma coluna alta (a
trilha da execução, o explorador de arquivos) passava da altura da janela, e o
compositor ia junto. Agora quem rola é a tela; o palco fica parado.

**Documentação** — o projeto ganhou site: instalação, modelos e quantização, o
harness agêntico explicado por partes (autorização, ferramentas, planos, Code
Mode, checkpoints, memória, MCP, automações) e as integrações, em inglês e
português: <https://pedro-canedo.github.io/openweights/>

## [0.2.0] — 2026-08-18

API key handling for the 9router configuration.

## [0.1.1] — 2026-08-18

A `.deb` install no longer offers an update button that would fail, and macOS joins automatic updates.

## [0.1.0] — 2026-08-18

First public release of **OpenWeights** — run local GGUF models with an agent that actually does the work: reads and edits files, runs commands, uses Git, browses the web, and checkpoints the project before it touches anything.

| System | File |
|---|---|
| Windows 10/11 (x64) | `OpenWeights_0.1.0_x64-setup.exe` |
| macOS 11+ (Apple Silicon and Intel) | `OpenWeights_0.1.0_universal.dmg` |

**No binary is signed** — signing needs a paid yearly certificate the project doesn't have yet, so your system will warn you:

- **Windows**: on "Windows protected your PC" → *More info* → *Run anyway*.
- **macOS**: right-click the app → *Open* on first launch, or run `xattr -cr /Applications/OpenWeights.app`.

On first launch the app downloads the llama.cpp runtime that matches your GPU (CUDA, Vulkan or CPU — a few hundred MB). That is why the installer is small: no GPU stack ships inside the package.

#### What's in it

- Hardware detection and a matching llama.cpp build, installed for you.
- Hugging Face GGUF search with a per-quantization verdict for *your* machine.
- Agent mode by default, with per-action approval and a project snapshot before the first change.
- "Tune for this machine": asks llama.cpp what each configuration costs on your card, applies one, and rolls back on its own if the model fails to load.
- 30+ tools — files, terminal, Git, web, data, MCP connectors — curated to fit the model's context window.
- Live CPU, RAM, GPU, VRAM, disk, network and tokens/s while you talk.

Known limits: models are only as good as they are — small ones still need the harness to nudge them, and the eval suite in `crates/agent/tests/live_model.rs` is how we measure that. Bug reports welcome.

---

[Comparar versões](https://github.com/pedro-canedo/openweights/compare) ·
[Todas as releases](https://github.com/pedro-canedo/openweights/releases)
