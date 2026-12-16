# What's new

## 0.30.1

**Strata's "Download and chat" opens the plan in view.** In families with many
sizes, such as Qwen4-35B-A3B, the "Before downloading" panel opened at the end
of the table, off screen, and the click seemed to do nothing. It now opens right
below the size you picked, with focus on **Download**.

## 0.30.0

**Giant models on your PC, with Strata.** llama.cpp runs a model when it fits
on the card, or on the card plus RAM.
[Strata](https://github.com/Niko1221/Strata) also spreads the model over the
SSD and keeps the experts it uses most close to the card — which is how MoEs
like Qwen3.8-Flash-Next, Qwen4-35B-A3B and Inkling 2 Mini answer on an ordinary
machine. It comes in as a second engine, with no terminal: the welcome window
asks which engine you want, and a picker at the top of the sidebar switches the
default engine whenever you like. In **Discover → Strata · giants**, each size
says whether it fits this machine and which one Strata itself recommends,
**Download and chat** prepares everything, and picking the model in the chat
switches engines on its own, because Strata wants the whole card.
It stays isolated in the app's folder, updates itself from a signed feed the
app checks, and a test runs twice a week against the newest version so the
automatic update catches no one by surprise. See
[giant models with Strata](/guide/strata).

**A current engine.** The app's llama.cpp jumps from August's b10441 to b12977
(v1.1.1): about 2,500 builds of fixes and support for models that came out
since, such as Qwen4 and Inkling 2, which first run now suggests. The CUDA 13
package on Windows is now 13.5 and still runs on driver 580 or newer. The
notice that a newer engine is out had stopped working without a word — llama.cpp's
"latest release" became a semver tag with no build number — and now reads the
recent builds again. The PrismML fork for ternary Bonsai models moves along to
`prism-b12303`, and MXFP4, NVFP4, FP8 and TQ1_0/TQ2_0 files are recognized with
the right bits per weight. See [models](/guide/models).

**OwCLI on Codex 0.174.** The agent catches up with two and a half months of
upstream fixes. Everything new that talks to OpenAI or to third-party clouds
ships turned off, so nothing leaves your machine, and MCP tools keep reaching
the local model: upstream started sending them in a format llama.cpp drops
silently, and OwCLI keeps translating them. A new agent tab also stops dying with "local database appears to be
damaged" — the databases were fine, two processes were just opening them at
once — and if a database is ever truly damaged, the app sets it aside and
reopens the tab on its own. See [OwCLI](/guide/owcli).

**Underneath.** Tauri 2.13 and Vite 8; the API reference now covers
`/v1/responses` and `/v1/messages`, and a reasoning level the model does not
accept returns HTTP 400 with the accepted ones. See the
[API reference](/integrations/api-reference).

## 0.28.0

**OwCLI gets projects, and a new conversation no longer opens in your home
folder.** With no folder chosen, the agent opened in your home folder, and
with the recommended sandbox it could write anywhere in it. Now each
conversation without a project gets a folder of its own under `~/OwCLI`, and a
**project** — a name and a folder, new or an existing repository — groups the
conversations held in it, as on claude.ai. Conversations can also be
**deleted**, with **Undo** for 8 seconds; an empty standalone folder goes with
it, and if it holds files the app asks first. See [OwCLI](/guide/owcli).

**Disable P2 for CUDA.** While CUDA runs, the NVIDIA driver keeps memory below
its stock clock, and generating tokens depends on that bandwidth. A new option
on the GPU power card writes a driver profile just for `llama-server` and
`llama-bench` that brings VRAM back to its stock clock — about 2–3% more
tokens per second on an RTX 3090. Unchecking deletes the profile. Windows
only; see [local API](/integrations/local-api).

## 0.27.2

**OwCLI no longer gets stuck on "high demand" after a cut-off tool call.** On a
big task, the model could be stopped in the middle of writing a tool call's
arguments; the engine hands that call back as complete, the agent keeps it, and
every later request failed with HTTP 500 — even "continue". The app now swaps
the cut-off call in the history for a notice that keeps its beginning, so the
model sees the call did not run and redoes it in smaller pieces. See
[troubleshooting](/guide/troubleshooting).

## 0.27.1

**OwCLI shows the model thinking.** Local models think before they answer,
sometimes for minutes, and the agent screen only said "Working". Sessions opened
by the app now show the model's reasoning as it writes it, so you can follow what
it is weighing instead of waiting in the dark. See [OwCLI](/guide/owcli).

## 0.27.0

**You can see what is running, errors say what to do, and a model's own
number of conversations finally counts.** `Ctrl+Shift+L` opens a logs panel
with everything under the app — the server, the decider, 9router, the OwCLI
gateway and OpenWeights itself — with filters, pause, copy and save; what the
server said while it started is still there when you open it later. In Local
Server › Performance, the command preview shows whether what is running is what
is configured, copies as a shell command with the API key masked, and sits next
to the recommendation ("Adjust for this machine") and the concurrency numbers,
now all in one place. Along the way we fixed a real bug: the global
`--parallel` went on the command line, which wins over a model's own section in
the Router, so a per-model number was silently ignored; now it is the default
in the INI and the model's number wins.

Errors turn into a card saying what happened and giving the button that fixes it
(install the engine, open Sources, start a new conversation, try again), with the
original text collapsed and copyable. Deleting a message can be undone for five
seconds; cancelling a download or deleting a model says how many gigabytes are at
stake first; AgenticOw only downloads after you click, with the size up front.
Settings gets a configuration backup (JSON, keys out unless you tick the box),
My Models a sortable table with multi-select delete, the chat's Advanced mode
`min_p`, penalties, seed, stop sequences, JSON answers and **Copy request**
(cURL, Python, JavaScript), and technical terms a **?** that explains them. The
`owcli` command can now be put on the PATH of any terminal (opt-in). See
[Local Server](/integrations/local-api), [Chat](/guide/chat),
[models](/guide/models) and [OwCLI](/guide/owcli).

## 0.26.1

**The OwCLI agent now answers with Ternary Bonsai 2 and Qwen3.8.** With those
models it showed "We're currently experiencing high demand" on every message,
even with the model working in chat: the model accepts a single system message,
and the agent sends several, so the engine refused the request. The app now
merges them before the request reaches the engine. 9router models also stop
giving "401 Missing API key" right after 9router starts: the app waits for the
key to appear and rebuilds the list by itself. See
[troubleshooting](/guide/troubleshooting).

## 0.26.0

**The OwCLI agent arrives in the app, and Discover says what is happening with
each download.** On the OwCLI screen, every new session offers two ways in: a
plain terminal or the OwCLI agent, our fork of OpenAI's Codex CLI, which reads,
writes and runs code in the folder you choose, thinking only with the app's
models. The first time, the agent installs itself: the app shows the size
before downloading, checks the package and tries the agent on your machine. It
does not talk to OpenAI or GitHub. In Discover, each file's button follows the
actual download, the recommended version comes first with its size on the
button, disk space is checked beforehand, and when the model is ready a notice
takes you straight to the conversation. See [OwCLI](/guide/owcli) and
[models](/guide/models).

## 0.25.1

**On Linux, the app window no longer goes blank when an emoji shows up.** The
browser engine inside the AppImage was built against one version of FreeType,
the library that draws fonts, and uses the system's. On systems with a newer
FreeType and colour emoji in the COLRv1 format, such as Fedora 44, it read the
colours of gradient emoji from the wrong place and crashed — a model ending its
answer with a smiling face was enough. The app now hides those fonts from its
own interface when the versions differ, and emoji show in black and white. The
first suggested model is also lighter to download: on a machine with a
graphics card, it comes in a 4 to 5 bits per weight version instead of the
top-quality one. See [troubleshooting](/guide/troubleshooting).

## 0.25.0

**Real terminals inside the app, and a shorter path for newcomers.** The
OwCLI screen opens real shells, side by side in a grid, that keep running when
you switch screens and tell you when they need you. It is also where Claude
Code, Aider and OpenCode now open: on Linux and macOS they used to run with no
terminal at all, and a terminal interface without a terminal cannot work. For
newcomers, the app starts in Simple mode, with a sidebar holding only what
leads to the first conversation, and first run goes all the way there: it
suggests a model that fits the machine, downloads it and opens Chat with it.
Existing users stay in Advanced, and nothing is out of reach: the command
palette (Ctrl+K) gets to any screen or action. On Linux with NVIDIA, Bonsai 2
moves from the CPU to the GPU, and every model that fits entirely on the card
gets faster, because the app used to leave the last layer out. See
[first run](/guide/first-run) and [the terminals](/guide/owcli).

## 0.24.2

**On Linux, AgenticOw opens folders again — and the Bonsai 2 chat on High
effort answers again.** The AppImage carries its own libraries (an older
glib, GTK, Python) and puts them ahead of the system's so the app finds what
it needs. Everything the app launched inherited that: AgenticOw's folder
picker, the `python3` and `curl` the agent runs in the workspace and the
browser behind links all died against the wrong library, and links did not
even show an error. Each system program now gets the system environment, and
the package stays with the app itself. In the chat, Qwen3.8 and Ternary
Bonsai 2 only accept their own reasoning levels and rejected the `high` that
High sent; the app now translates the effort into the level the model
declares in its file. See [the chat](/guide/chat).

## 0.24.1

**AgenticOw thinks only with OpenWeights' models.** Opening AgenticOw with no
local server running and no provider set up used to land on the upstream's
onboarding, asking for a DeepSeek API key — a provider that has nothing to do
with the app. AgenticOw now has no provider of its own: DeepSeek's provider
and its web search are out of the build, and its brain always comes from the
sources you set up in OpenWeights. When there is no model yet, the screen shows
the Local Server, OpenRouter and 9router with what each has and the next step,
starting the Local Server right there when the library already has a model.
See [the coding agent](/guide/harness).

## 0.24.0

**The coding agent is now AgenticOw, and it updates with the app.** Until
this version the app installed the DeepSeek Harness from npm, at a version
fixed in each release — and it could not move past it. The newer releases
crash while starting in the mode the app uses and switched to a login cookie
that the embedded panel never received, so the app stayed on an old version
while the project moved on. AgenticOw is our own fork of the DeepSeek Harness
(MIT), kept the way Cursor keeps VS Code: the upstream core, our layer on top,
regular syncs. We build its runtime in our own CI, so a new AgenticOw ships
inside a new OpenWeights and arrives through the same update.

The first open no longer spends ten to thirty minutes resolving npm packages.
It downloads one prebuilt package for your system, checks it against the
sha256 and size built into the app, and starts; after that it opens in
seconds. The interface lives inside the main window instead of a separate
panel, so going to Chat and back never reloads the session, and it speaks
Portuguese as well as English, following the app language.

The models it sees stay current while it runs: starting the engine,
downloading or deleting a model, turning Jev on, changing the OpenRouter key
or favourites and starting 9router all update its model picker without a
restart. API keys now live only in the process memory. The upstream telemetry
and feedback reporting are switched off. Your DeepSeek Harness sessions and
settings are copied over on the first open, and the original folder is left
alone. See [the coding agent](/guide/harness).

## 0.23.1

**Linux gets its engine and its GPU.** Until now the app on Linux asked for the
llama.cpp package built for Windows, and setup stopped at "llama-server not
found inside …-bin-win-cpu-x64.zip". It now downloads the Linux package:
Vulkan when there is a graphics card, CPU when there is not. The llama.cpp
version the app uses does not publish CUDA builds for Linux, so NVIDIA cards
run through Vulkan too, which the proprietary driver already installs.

GPU detection, which only existed on Windows, now works on Linux: NVIDIA is
read through the driver (NVML), with the same numbers as on Windows, and AMD
and Intel through what the kernel reports. That is why the welcome screen no
longer says "No dedicated GPU" on a machine that has one, the hardware monitor
shows usage, VRAM, temperature and power draw, and the power limit of NVIDIA
cards shows on Linux too — applying a new one asks for the system password.

The one-line installer now gives the AppImage shortcut the app icon, and the
open window is tied to it in the dock instead of showing the generic gear. If
you already installed it, run the installer again.

## 0.23.0

**Decisions run on your GPU.** The Jev decision layer no longer depends on the
OpenRouter API: a **local decider** — a second `llama-server` built from the
parallel-decision fork of llama.cpp, with a small model dedicated to deciding
(Qwen2.5-1.5B-Instruct by default) — answers how much reasoning each message
needs in milliseconds, without the message leaving the machine. Install it with
one click from the new **Decisions** tab in Model sources; the engine and the
model show up in the downloads panel, and the decider starts and stops together
with the local server. Jev on OpenRouter becomes the fallback, used only when
the local decider is not installed, is still loading, or fails — and you can
switch the fallback off to keep decisions strictly local. The chat's run details
and the `x-openweights-jev` header now say which decider answered.

The technique is the one the decider is named after: instead of writing JSON
token by token, the server scores only the first token of each allowed value of
each field, in parallel, from a cached prefix. Answers can never fall outside
the schema. The local proxy on `127.0.0.1:11712` also forwards
`POST /v1/decision`, so coding agents, the gateway and the decision playground
can ask their own structured questions. See
[External model sources](/integrations/providers#decisions-the-reflex-in-front-of-your-models).

The decider holds about 2.6 GB of VRAM while it runs, so it switches itself on
only on GPUs with 12 GB or more; below that the card shows the cost and lets you
turn it on by hand. Windows and Linux with an NVIDIA GPU on CUDA 13 for now.

## 0.22.3

The coding agent's panel window now opens the address the harness prints when
it starts, instead of rebuilding one from the port number, and the readiness
check queries that same address. Newer harness releases announce an address
that carries a session credential and refuse the page without it, so this is
what keeps the panel opening. The harness version the app installs is
unchanged: the one published after it does not finish starting up in our tests.

## 0.22.2

Optimizing or tuning a Bonsai model no longer ends in "the comparison was not
completed". Every measurement runs a llama.cpp binary against the model file,
and the app was always reaching for the official one, which cannot open these
files. Each measurement now uses the engine that can: the PrismML one for a
Bonsai, the official one for everything else. The MoE-cache arm is skipped for
Bonsai models, because that is a different fork.

## 0.22.1

Installing the PrismML engine on Windows failed with "Access denied": the
app ran the freshly extracted `llama-server --version` and moved the folder
right after, while Windows still held the executable. The folder is now moved
first and checked in place, and the move retries when the antivirus is still
scanning new files.

## 0.22.0

**Bonsai models run.** PrismML's Ternary Bonsai 2 files (`PTQ1_0`, `PQ2_0`)
use tensor types the standard llama.cpp refuses, and until now they ended in
an HTTP 500. The app now reads the tensor types from the file header, knows
which files need PrismML's fork of llama.cpp, and **installs that engine
together with the download** — one click, both progress bars in the downloads
panel. Picking a Bonsai model restarts the local server on the PrismML engine;
picking any other model restarts it on the official build. The Local Server
header says which one is running. A Bonsai model without the engine shows an
**Install PrismML engine** button in the chat and in the library instead of an
error. See [models](/guide/models#bonsai-models-and-the-prismml-engine).

Deleting a model while the server is running no longer leaves a ghost entry
that the chat could still pick (and that answered HTTP 500): the model is
unloaded at once and the server restarts when idle.

## 0.21.0

**Jev** joins **Sources → OpenRouter** as a decision layer for local models. A
TypeSafe decision model, reached through the OpenRouter key, looks at each
message and decides whether the local model should think and how hard — none,
medium or high — instead of the conversation's fixed effort. Simple messages
answer faster; hard ones keep the full budget. The answer's run details show
what was decided.

The same decision reaches the coding agents: with the switch on, a small local
proxy on port 11712 sits in front of the engine, and the DeepSeek Harness and
the other agents the app launches are pointed at it. Streaming and every other
request pass through untouched; whenever Jev cannot decide, the request goes
as the agent sent it. Off by default, and the card says what leaves your
machine when it is on. See [external model sources](/integrations/providers#jev-a-decision-layer).

## 0.20.5

9router can be updated directly in **Sources → 9router**. The screen checks
the version available on npm, shows the installed version and offers **Update**
when a newer version is available. Accounts and settings are preserved; a
running service restarts after the replacement and may interrupt requests
in progress.

The new package is prepared before replacing the installation. Download or
preparation failures leave the previous package intact, and npm progress appears
on screen. The **Local machine (llama.cpp)** tab brings together the engine
controls, including checks and updates. OpenRouter receives updates as an
online service.

## 0.20.4

The Studio home screen now has project cards and a history that distinguishes
preparation, training and comparison. Search by name, model or stage and filter
ready models to open them directly in chat. Dates and identifiers help tell
runs of the same document apart.

The module-management and MVP-import section has been removed from this screen.
Navigation saves your project before starting another, and the layout supports
narrow windows in light and dark themes. See the [Studio guide](/guide/studio).

## 0.20.3

Training Studio now has persistent projects, so sources, prepared datasets,
runs and model lineage stay together. The base-model picker includes Qwen3
0.6B and Qwen3 1.7B, with resource estimates and safe import validation for
Hugging Face repositories or local safetensors folders. Quick and recommended
recipes, an Advanced panel, preflight checks and base-versus-trained comparison
make the path from a document to a chat model easier to inspect.

The packaged desktop also starts the Python Studio backend and its UI from the
private runtime included by Tauri. The [Training Studio guide](/guide/studio)
explains the new project and model workflow.

## 0.20.2

Fixes the actual Studio download failure on Windows: the file was opened in
append-only mode, which prevented resizing it before receiving data. Version
0.20.1 did not resolve this issue. Update and retry installation; existing
downloads can resume without deleting your data.

## 0.20.1

The Training Studio installer now handles an existing Windows runtime marker
without failing with `Access denied (os error 5)`. It retries short antivirus
locks and provides a concrete recovery message. The [Training Studio guide](/guide/studio)
now covers preparation, OCR, resume, resource checks, and troubleshooting.

This page covers what changed in the app you would download today, and why.
The full history of every version is in the [changelog](/guide/changelog);
installers live on
[GitHub](https://github.com/pedro-canedo/openweights/releases).

## 0.20.0 — Studio through the updater

Version 0.20.0 removes the desktop prerelease suffix and provides rebuilt,
signed update artifacts. It includes the optional training Studio and local OCR
described below, using the same verified runtime packages.

## 0.20.0-rc.1 — optional local training Studio

The release candidate adds **Train**, with a private Windows runtime, automatic
data preparation, optional local OCR and Q4_K_M export into the model library.
The first recipe uses Qwen3-0.6B and was exercised on an RTX 3090. A short run is
an experiment, not a guarantee of accurate answers. This candidate is separate
from the stable updater channel; training initially targets Windows with NVIDIA.

## 0.19.3 — a clearer workspace

Settings, model sources, the DeepSeek Harness and My Models now share a clearer
visual hierarchy. Management screens explain their purpose, put the main action
where you expect it and keep technical details available without competing with
the next decision.

My Models adds search, library totals and more room for model names. Source
cards explain local llama.cpp, 9router and OpenRouter and open the right
controls. The light theme, narrow layouts, keyboard focus and both translations
were reviewed together.

## 0.19.2 — what the new choice took with it

Letting you pick which measured configuration to use meant loosening the guards
around applying one. One of those guards was doing two jobs, and only one of
them was in the way.

The old check refused to apply unless the profile in use was exactly the one
from before the measurement. That blocked switching between measured options —
the whole point of the new screen — so it went. But it also blocked applying on
top of an adjustment someone made by hand *after* measuring, and that half had
no replacement: change a flag, click "use configuration", and the adjustment was
gone without a word. The two cases are now told apart, and a hand-edited profile
is flagged before the click rather than refused after it.

Two more things came out of the same review. A profile that says nothing about
which engine to use was being read as "use the official one" — and the tuning
advisor never fills that field, so accepting a flag recommendation quietly moved
anyone on the optional engine back to the official one. And a failure while
reverting the engine could abort before the profile was restored, leaving the
new configuration saved with the engine stopped.

All three passed the test suite, the linter and the formatter. None of them was
visible without reading what the change removed alongside what it meant to
remove.

## 0.19.1 — the benchmark was timing its own repetition

The same model, the same profile and the same machine reported 129 tok/s in
the optimization screen, 28 in the performance history and 31 in an actual
conversation. The optimization was the one that was wrong.

Its long prompt was the short one repeated thirty-two times. That looked
harmless and was not: a profile with n-gram speculation lets the draft find the
continuation *inside the prompt itself*, acceptance goes to the ceiling, and
generated-tokens-over-generation-time stops describing the model and starts
describing how repetitive the test text is. The arithmetic matches the symptom
exactly — a draft of up to 4 tokens, and 32 × 4 = 128.

The performance history never fell for it, because `llama-bench` does not use
speculation at all; neither did chat, which reads real text. That is why those
two agreed on about 30 and only the optimization stood apart.

The long prompt now carries four different function shapes and four different
tasks. Varying only the identifier would not have been enough: a single body
under different names still repeats `for value in values { if *value > limit {`
in every block, and a sequence like that is precisely what an n-gram copies.

## 0.19.0 — choose the configuration you measured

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

## 0.18.4 — the download was freezing the whole machine

Parallel downloading, added in 0.18.2, made transfers much faster and then
started freezing everything: the app stopped responding, the pause button did
nothing, and other applications froze along with it. Task Manager showed the
whole bug on one line — **85 MB/s of disk with 0 Mbps of network**. The app was
writing 85 megabytes a second without downloading anything.

On NTFS, setting a file's length moves its end but not its *valid data length*.
Writing into the middle afterwards makes the system physically zero everything
in between first, so the new file cannot expose whatever was in those sectors.
While downloads were sequential this never showed: the file grew byte by byte
and the valid data length went with it. Pre-allocating and then writing from
eight connections at once inverted that — each connection starts far into the
file, and each one triggers a multi-gigabyte zeroing. The disk belongs to the
whole system, so the whole system waited.

Marking the file sparse tells NTFS the untouched regions are holes, and a hole
needs no zeroing. Measured here on a 16 GiB file, writing 1 MiB at the 14 GB
mark: 9.54 s before, 0.51 ms after.

The status bar also stopped breaking. Written labels cost more width than the
numbers they introduced, so on smaller screens "26 GB / 64 GB" split across two
lines and the bar grew. Each meter now carries a pictogram and puts its name on
hover.

Two smaller things in the same release. The performance history table always
filtered by model, but never said which one — and a generation figure means
nothing without the model that produced it, which is how 32 tokens/s in one
table and 143 in another screen could look like a contradiction. Each row also
became a button that returns to that configuration, for the times a change
turns out worse. And an optimization that ends without a winner stops offering
"restore": nothing was applied, so there is nothing to undo.

## 0.18.3 — a public catalogue was hiding behind an expired session

A Hugging Face login lasts a few hours. **Discover**, the model README and the
quantization list each took the client that was built when the window opened,
token and all, and never refreshed it. Once that token expired the Hub answered
401 and the whole screen collapsed into "Something went wrong" — even though
the model catalogue is public and needs no token at all. Refreshing the session
before asking fixes it; on top of that, search now retries anonymously if the
token is refused, so a revoked session cannot hide a public list either.

The error card was part of the problem. It said "Something went wrong" and
dropped the reason into the browser console, where nobody looks. It now carries
a technical details section with the actual message — which is how this bug was
found in the first place, by reading a 401 the app had been swallowing.

## 0.18.2 — a model that was there all along, and a download that uses the line

Large Hugging Face repositories keep each quantization in its own folder —
`UD-Q2_K_XL/`, `UD-Q4_K_XL/`. The downloader preserved that path; the library
scan stopped one level short, at `<author>/<repo>`. So a 73 GB model could
finish downloading, sit on disk with every shard at the exact size the Hub
publishes, and never appear in **My Models**. Nothing said it was there.
Deleting and downloading again would have produced the same silence. The scan
now goes into those folders, and models already on disk show up on the next
launch without re-downloading anything.

Downloads also stopped using a single pipe. A 73 GB transfer was moving at
8 MB/s on a 206 Mbps line, and it was not the Hugging Face end: the CDN hands
over 20 MB/s when you ask in parallel. One TCP connection carries at most
`window ÷ round-trip time`, and the round trip to the LFS CDN is 146 ms. The
app opened one connection per file, and downloaded files one after another.

Now the shards of a model download together, and each large file is split into
ranges with a connection of its own. That last part came with a catch worth
knowing: the CDN speaks HTTP/2, and over HTTP/2 an HTTP client multiplexes
concurrent requests to the same host onto a *single* TCP connection — so eight
ranges went right back to sharing one window, and the parallelism was
decorative. Asking for HTTP/1.1 on the byte transfers is what made it real.

Measured end to end against the Hub, the same 742 MiB file went from 41.9 s to
21.9 s, peaking at 51.5 MB/s, and the reassembled file's SHA256 matched the
published one exactly. Files under 16 MB keep a single connection, because a
small file finishes before a fresh connection stops accelerating.

On Windows, the desktop shortcut is back. It had been created only on a fresh
install: the Tauri installer's shortcut routine bails out when it is running as
an update, and the app's updater always runs it that way. So anyone who
installed once and has updated ever since never got a shortcut, no matter how
many versions went by — the app was there, and finding it meant searching the
Start menu. The rule itself is right, since a shortcut someone deleted on
purpose should not come back behind their back; it just could not tell "deleted
it" from "never had one". Now a mark in the registry tells them apart.

## 0.18.0 — one button decides the engine, the threads and the expert cache

Tuning a mixture-of-experts model used to mean knowing that a llama.cpp fork
with a GPU expert cache exists, building it, guessing how many cache slots fit
on the card, and comparing it against the official engine by hand. Almost
nobody does that — and whoever does it once never redoes it after switching
models.

**Optimize for my computer** runs the whole cycle. It downloads the optional
engine at a pinned revision, checks its identity and SHA256 against the
release, runs the binary to prove it actually exposes the capabilities it
claims, and only then measures: your current profile, two thread counts, and —
when the GGUF declares routed experts — the fork without cache and with 16, 32
and 64 slots. Warmup discarded, three repetitions, a short prompt and a long
one, median with range, observed RAM and VRAM.

The official engine stays the default, and the optional one is only considered
when the model file itself says it has routed experts. Cache sizing reads the
file's own geometry rather than a bytes-per-parameter table that would age with
every new quantization; without that geometry the fork arm does not run, and
says why. If the package has no published digest, the app refuses to execute an
unverified binary and stays on the official engine.

Nothing is applied on its own. Your manual profile is preserved, applying
stores exactly what was measured, and hardware, engine or model file changing
after the fact invalidates the evidence instead of silently applying it.

Gated models also stopped asking for a pasted token: signing in to Hugging Face
happens in the browser. Users who had already accepted a licence were seeing
the "gate closed" warning forever, because it came from a repository field that
never changes; the verdict now comes from asking the gate itself. And a missing
token, a revoked token and an unaccepted licence — three different problems —
stopped sharing one sentence.

Icons stopped being text characters. Thirty glyphs — `✓ × ▾ ▸ ♥ ↓ ↑ ↗ ⚠ ⧉ → •
⭐` — were standing in for icons across sixteen files, which meant the system's
installed fonts, not the app, decided their shape and weight. They are now line
pictograms drawn on one grid with one stroke weight. Where the drawing carries
the meaning on its own — the arrow that tells a download rate from an upload
one, the heart that says a number is likes — it is announced to screen readers
instead of hidden.

## 0.17.0 — smoother chat and comparable configurations

Long conversations are virtualized, streaming updates are batched at 50 ms,
and code highlighting waits until the answer finishes. Cancelling keeps the
partial response. Background generations no longer refresh every conversation.

Explicit waiting phases and persistent run metrics distinguish queue time,
model loading, reasoning and visible answers. Local work respects the configured
capacity; automatic titles have lower priority and use bounded input.

**Local Server → Performance** can now compare the current configuration with
an advisor candidate using warmup and three repetitions per configuration.
Results include ranges, an inconclusive verdict for noisy measurements, and
explicit apply/restore actions. See [Chat performance](./performance) for the
workflow and measurement limits. This release does not claim faster model inference.

## 0.16.1 — the engine check read the wrong number

Fixes a 0.16.0 bug that showed up for everyone: the engine card said **"the
engine is installed but won't run"** even while llama.cpp was serving a model.

The output of `llama-server --version` is
`version: 0.1.0-dev (build 10441, commit 0177dcc73)`, and the check read the
first number after `version:` — the zero in `0.1.0-dev`. Since the folder is
named `b10441` and the binary "answered" build 0, the verdict was a mismatch
between folder and contents. The number now comes from `build`, which is where
it always was.

## 0.16.0 — the screens gained shape, and the engine gets checked

### The engine is verified, not assumed

The app installs its own llama.cpp, in its own folder, isolated from anything
you may have on your system. Until now the Settings card read
`b10441 · cuda13 · installed` — a version number that came from the build the
app *would* install, plus the presence of a file on disk. Both halves could be
wrong at the same time: someone who updated OpenWeights read the new number
while still running the old build, and a CUDA package missing its runtime DLLs
passes a file check and only fails when you load a model.

The app now **runs** `llama-server --version` and reads the build the binary
itself reports. The answer is one of five, each with its own fix:

| Verdict | What it means |
|---|---|
| **Ready** | It ran and answered with the build this release expects |
| **Not installed** | First run, or the folder was deleted |
| **Update available** | The disk has another build than this release was tested with |
| **Wrong variant** | Your GPU or driver changed since the install |
| **Won't run** | The files are there and the executable does not start |

The check runs on its own shortly after startup, and whatever needs attention
shows as a dot on the **Settings** item in the sidebar — you find out before a
conversation fails, not during one. Builds left behind by past updates are
listed with their size and a button that reclaims the space; the one in use is
never touched.

### Local Server: a pinned status bar and four tabs

The screen used to be eleven cards of identical weight. Now the server state —
running or stopped, the address with a copy button, the loaded model and the
generation speed — stays pinned at the top while you scroll, and the rest is
organised by the question you arrive with:

| Tab | What's in it |
|---|---|
| **Overview** | Connect, use it in another app, and what has been served |
| **Performance** | Configure llama.cpp, speculation, benchmark history, GPU power |
| **Network** | Port, local-network access, concurrency, extra GPU on the network |
| **Advanced** | Global flags and the server log |

On a fresh install, Overview opens with three numbered steps — start it, copy
the address, paste it into the app that will use it. They disappear on their
own once the server answers its first request.

### The harness tells you when it is out of date

The version shown is now the one actually installed, read from the package's
own manifest. Every time you open the screen the app compares it with the
version this release ships; a mismatch becomes **update pending**, with the
button that resolves it. The latest version published on npm appears as
information — the app installs the one that passed our tests.

### Model cards render as text again

Hugging Face READMEs are Markdown mixed with HTML, and the app used to show
that HTML literally: a wall of `<div style="display: flex">` where the model
description should be. It is now translated to plain Markdown — links, images,
tables and code blocks included — before it reaches the screen.

### Settings, Sources, and the brand

Settings is ordered by what matters (engine, credential, preferences, machine),
and the Hugging Face token now says whether one is saved — a filled password
field looks exactly like an empty one. Sources replaced the list of status dots
with one card per source, and clicking a card takes you to the tab where that
gets resolved; the OpenRouter catalogue says how many models you have pinned
(only pinned ones reach the chat picker) and warns when the list was cut short.

The mark inside the app is now the same geometry as the icons, generated from a
single source instead of being redrawn by hand in two places.
