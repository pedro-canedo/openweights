# Models and quantization

## GGUF, and only GGUF

OpenWeights runs models through llama.cpp, which reads **GGUF** files. MLX
(Apple's format), safetensors, GPTQ and AWQ do not run here. When you land on a
model that only publishes one of those, the app says so and offers to look for
the GGUF version — for popular models, someone has almost always published one.

## What quantization actually costs you

Quantization is how many bits each weight keeps. Fewer bits means a smaller
file, less memory and faster generation, at some loss of quality:

| Quantization | Rough size vs. F16 | Typical use |
|---|---|---|
| `Q8_0` | ~50% | closest to the original, if it fits |
| `Q6_K` | ~40% | very close, common on 24 GB cards |
| `Q5_K_M` | ~33% | good balance |
| `Q4_K_M` | ~28% | the usual default — most quality per GB |
| `Q3_K_M` | ~22% | when nothing else fits |
| `Q2_K` | ~16% | last resort, visible degradation |

The rule that matters is simpler than the table: **the whole model in VRAM beats
a better quantization split with the CPU**. A `Q4_K_M` fully on the GPU is
usually faster *and* more pleasant than a `Q6_K` spilling into system RAM.

## Reading the colours

Pick a model in **Discover** and the panel on the right scores every one of its
files against your actual hardware:

- <span class="ow-verdict ow-verdict--gpu"></span> **Green** — fits fully in VRAM, with room for the context window.
- <span class="ow-verdict ow-verdict--moe"></span> **Blue** — a mixture-of-experts model with its routed experts in system RAM. Not a downgrade: see below.
- <span class="ow-verdict ow-verdict--split"></span> **Yellow** — part of the layers go to the CPU. It works; it is slower.
- <span class="ow-verdict ow-verdict--cpu"></span> **Grey** — CPU-only. Usable for small models, painful for large ones.

The score accounts for the context window too, because the KV cache lives in the
same memory: a model that fits at 4k tokens may not fit at 32k.

### Why the blue is not a yellow

A mixture-of-experts model with 35 billion parameters reads, per token, the
weights of about eight experts — not all of them. The rest sit still, and a
weight that sits still does not need fast memory. Keeping the routed experts in
system RAM leaves attention whole on the card, which is the split that works;
painting it yellow would say "much slower" about the configuration that makes
the file fit at all. That is how a 22 GB file answers in real time on a 6 GB
card.

## What the panel tells you

Beside the files, the detail panel answers the two questions that used to send
you to the browser:

- **What this model can do** — vision, tools and reasoning. None of it is
  guessed from the name: vision is the tag its own author chose, and tools and
  reasoning come from the chat template llama.cpp actually executes. If the
  branch is there, the capability is real.
- **What its author wrote** — the repository's model card, rendered in the app.

In the results list, a badge flags the clear cases: **Fits the GPU** when the
model's 4-bit version fits entirely on the card, and **Too big** when it does
not fit even adding the card's memory to the system's. It is an estimate from
the parameter count, so only the extremes become a badge; the middle (a model
split between card and CPU, or an MoE with its experts in RAM) is left to the
detail, which does the math for each version.

The version recommended for this machine comes first, with its size on the
button itself (**Download recommended**); the others sit under **Other
versions**, in the usual order. Before starting, the app checks the disk space
— what this download still needs, plus what the other downloads in progress
still need, plus 1 GB of headroom — and, if it does not fit, says how much is
missing instead of stopping halfway.

Each file's button follows the actual download: **Download**, **Downloading…**
with the percentage, **Resume** if it was paused, **Try again** if it stopped
with an error (the reason shows right below) and **Chat** once the file is in
your library, with the **In your library** badge. If a download does not even
start, a notice says why. When a download finishes, a notice that the model is
ready shows up on any screen, with **Chat**; with the app window unfocused, a
system notification comes too.

## My Models

Everything downloaded shows up in **My Models**, with size and quantization, a
shortcut to chat, and delete. Models imported by hand — dropped into the folder
without going through Discover — appear marked as such.

The **Table** view (next to the search box, and remembered) lists the same
models by column — name, source, quantization, size — sortable with a click.
Tick several rows to delete them at once: the dialog says how much space comes
back before anything is removed. **Open folder** shows the file in your file
manager. Discarding a download, or deleting a model, always says how many
gigabytes are involved first.

Downloads that stopped halfway are listed apart, with **Resume** and
**Discard**. Resuming survives closing the app and rebooting the machine.


## Tuning, without you tuning anything

Every knob llama.cpp exposes — context size, KV cache type, flash attention,
how many layers go to the GPU, how the load splits across two machines — has a
right answer for *your* hardware and this model. The app finds it on its own.

It does not guess. Three things are asked rather than estimated:

| Question | Who answers |
|---|---|
| Which devices exist and how much is free on each | `llama-server --list-devices`, including the borrowed GPU when a pair is up |
| How many layers this model really has | the GGUF header (`block_count`) |
| How much memory a configuration costs | `llama-fit-params`, in about a second and a half, without loading the model |
| How many experts fire per token, and how much of the file is routed expert | the GGUF header — and, before you download, the `config.json` of the repository the `base_model:` tag points to |

With those, a directed search converges on a configuration: the largest context
that still keeps the weights on the GPU, compressing the KV cache only when the
window demands it, flash attention on where it helps, and the split ratio taken
from real free memory.

For a mixture-of-experts model that does not fit, the search is a different
one. Instead of splitting layers — which sends attention to the CPU, and
attention runs on every token — it looks for the smallest number of expert
layers that have to live in system RAM. Because memory cost falls monotonically
as that number rises, a binary search finds it in about seven questions to
`llama-fit-params`, rather than the dozens of load-and-retry cycles the manual
recipe asks for.

It runs by itself in the background once the engine is up, and again when the
device set changes — pairing with another machine changes what fits as much as
swapping a card. Each model remembers the fingerprint of the situation it was
tuned for (machine, engine version, devices), so nothing is measured twice.

**What you chose by hand is never touched.** The automatic pass only fills what
it left itself, or what was never set. And because the Router preset is read at
boot, a configuration found while the engine is running takes effect the next
time it starts — the screen says so.

### When you want to see the numbers

**My Models → Tune for this machine** takes you to Local Server › Performance
with the panel already open for that model: every candidate with the
memory it costs per device, which one was picked and why, and the option to
measure real tokens/s with `llama-bench` instead of trusting the estimate. It
is there for when you want to look, not because the app needs you to.

From there, **Full configuration** takes you to the Local Server screen, where
the same configuration is editable flag by flag — including the ones this panel
never proposes. See
[configuring llama.cpp](/integrations/local-api#configuring-llama-cpp).

::: tip One thing we cannot do for you
On Apple Silicon, macOS caps Metal at about 75% of unified memory. Raising it
needs a terminal and your password, so the app shows the command instead of
running it.
:::

## Bonsai models and the PrismML engine

PrismML's **Ternary Bonsai 2** models ship in two file formats, `PTQ1_0` and
`PQ2_0`, that use tensor types the standard llama.cpp does not know. The
official engine the app pins refuses those files as "unknown type"; only
PrismML's fork of llama.cpp opens them. The app treats this as a fact about
the file, not something for you to manage.

Before the download, the quantization drawer says which files need the
PrismML engine and that it will be **installed together with the download** —
one click starts both, and the downloads panel shows both progress bars. After
the download, the app reads the file header and knows for sure.

When you pick a Bonsai model in the chat, the local server restarts on the
PrismML engine; pick any other model and it restarts back on the official
build. The Local Server header says which engine is running. If a Bonsai model
ends up in your library without the engine (imported by hand, or the install
failed), the model card and the chat show an **Install PrismML engine** button
instead of an error.

Tuning and optimization work the same way: a measurement runs a llama.cpp
binary against the file, so for a Bonsai model they run the PrismML one.

On Linux with an NVIDIA card, a `PQ2_0` file gets the fork's **CUDA 12.8**
build (about 792 MB to download, about 1.1 GB on disk): the fork's Vulkan build
runs that format on the CPU. The fork's release does not bundle NVIDIA's CUDA
runtime and cuBLAS, so the app downloads them from NVIDIA's own packages on
PyPI, pinned by size and checksum, and keeps only the three libraries and
their license next to the engine. Before calling it installed, the app checks
that the engine sees your card. The Vulkan build keeps serving `PTQ1_0` files
without downloading anything; where CUDA is not possible (AMD or Intel, a
driver older than 570, an RTX 50), prefer the `PTQ1_0` file, which runs on the
GPU through Vulkan.

Not every Bonsai file needs the fork: the first-generation `Q1_0` and the
`Q2_g64` file of Ternary Bonsai 27B run on the official build.
